// The canvas draws the focus ring. Browser controls expose the same rows to assistive technology.
let dialog, spoken, heading, buttons, nameField, status;
let commands = [];
let syncing = false;
let composing = false;
let isGrid = false;
// Where the drawn box for letters is, as fractions of the canvas, and the last share of the canvas
// a phone's keyboard was said to leave in view.
let field = null;
let inView = '0,1';
const background = [];
let canvas, focused;

// The host starts with a disabled track. Keep nicknames off shared frames
// even between controller packets and while the tab is in the background.
let pictureListener, pendingPaint;
let primed = false;
let live = false;

function notifyPicture(listener, allowed) {
    try {
        listener?.(allowed);
        return true;
    } catch {
        console.warn('The room could not change picture visibility.');
        return false;
    }
}

function resetPicture() {
    if (pendingPaint !== undefined) cancelAnimationFrame(pendingPaint);
    pendingPaint = undefined;
    primed = live = false;
}

function holdPicture() {
    resetPicture();
    notifyPicture(pictureListener, false);
}

function visibilityChanged() {
    if (document.hidden) holdPicture();
}

export function watch_picture(listener) {
    const previous = pictureListener;
    pictureListener = listener;
    resetPicture();
    if (listener) document.addEventListener('visibilitychange', visibilityChanged);
    else document.removeEventListener('visibilitychange', visibilityChanged);
    if (previous && previous !== listener) notifyPicture(previous, false);
    if (pictureListener === listener) notifyPicture(listener, false);
}

export function sharing_picture() { return Boolean(pictureListener); }

// A room can already be masking names while it waits for a safe frame to copy.
export function picture_allowed() { return Boolean(pictureListener && live && !dialog && !document.hidden); }

export function frame_presented() {
    if (!pictureListener || live || dialog || document.hidden || pendingPaint !== undefined) return;
    // Subscription can happen after the HUD has been queued. Discard that
    // presentation and require another successful frame on a later paint.
    pendingPaint = requestAnimationFrame(() => {
        pendingPaint = undefined;
        if (document.hidden || dialog) return;
        if (!primed) {
            primed = true;
            return;
        }
        const listener = pictureListener;
        if (notifyPicture(listener, true)) {
            if (listener === pictureListener && primed) live = true;
        } else if (listener === pictureListener) {
            holdPicture();
        }
    });
}

// Winit cancels every key at the canvas. Let the browser move focus in either
// direction when the game has no use for Tab. The dialog handles its own keys.
function leaveCanvas(event) {
    if (!dialog && event.key === 'Tab' && event.target === document.getElementById('game-canvas')) {
        event.stopPropagation();
    }
}

let tabEnabled = false;
export function page_tab(enabled) {
    if (enabled === tabEnabled) return;
    tabEnabled = enabled;
    if (enabled) document.addEventListener('keydown', leaveCanvas, true);
    else document.removeEventListener('keydown', leaveCanvas, true);
}

function keepFocus(event) {
    if (dialog?.contains(event.target)) return;
    // Restoring focus after a canvas click must not queue the old row over the hit target.
    const previous = syncing;
    syncing = true;
    try {
        focused?.focus({preventScroll:true});
    } finally {
        syncing = previous;
    }
}

// The real box lies over the drawn one and shows nothing of itself. A finger has to land on it: a phone
// opens its keyboard for nothing less, and iPhones zoom in on text smaller than 16px.
function placeField() {
    if (!nameField) return;
    const style = nameField.style;
    if (!field || !canvas) {
        style.cssText = '';
        // Moving an element drops its focus, so only when it has to.
        if (nameField.parentElement !== spoken) heading.after(nameField);
        return;
    }
    if (nameField.parentElement !== dialog) dialog.append(nameField);
    const box = canvas.getBoundingClientRect();
    Object.assign(style, {
        position: 'fixed', left: '0px', top: '0px', margin: '0', padding: '0', border: '0', boxSizing: 'border-box',
        width: `${field[2] * box.width}px`, height: `${field[3] * box.height}px`,
        opacity: '0', fontSize: '24px', textAlign: 'center', textTransform: 'uppercase', zIndex: '1',
    });
    // An ancestor can be what "fixed" is measured from, so measure where the corner really is.
    const origin = nameField.getBoundingClientRect();
    style.left = `${box.left + field[0] * box.width - origin.left}px`;
    style.top = `${box.top + field[1] * box.height - origin.top}px`;
}

function sayInView(top, bottom) {
    const share = [top, bottom].map(edge => Number(edge.toFixed(3))).join();
    if (share === inView) return false;
    inView = share;
    commands = commands.filter(command => command.InView === undefined);
    enqueue({ InView: [top, bottom] });
    return true;
}

// A phone's keyboard covers the page without resizing it. While somebody types, the game draws in
// the part of its canvas that is still in view.
function followKeyboard() {
    placeField();
    const view = window.visualViewport;
    const isTyping = field && canvas && document.activeElement === nameField && matchMedia('(pointer: coarse)').matches;
    if (!isTyping || !view || Math.abs(view.scale - 1) > 0.01) {
        sayInView(0, 1);
        return;
    }
    const box = canvas.getBoundingClientRect();
    const share = y => Math.min(1, Math.max(0, (y - box.top) / box.height));
    const top = share(view.offsetTop);
    const bottom = share(view.offsetTop + view.height);
    if (bottom - top >= 0.1) sayInView(top, bottom);
}

function watchKeyboard(watch) {
    const change = watch ? 'addEventListener' : 'removeEventListener';
    window.visualViewport?.[change]('resize', keyboardResized);
    window.visualViewport?.[change]('scroll', followKeyboard);
    window[change]('scroll', followKeyboard, { passive: true });
    window[change]('resize', followKeyboard);
}

function keyboardResized() {
    // Bring the top of the canvas up before measuring, so the most of it stays in view.
    const view = window.visualViewport;
    const isShort = view.height < document.documentElement.clientHeight - 80;
    if (field && isShort && document.activeElement === nameField) canvas?.scrollIntoView({ block: 'start' });
    followKeyboard();
}

// What is still in view is a fact about the phone, not something a player asked for.
export function clear_player_input() { commands = commands.filter(command => command.InView !== undefined); }
export function next_player_command() { return JSON.stringify(commands.shift()); }
function enqueue(command) {
    if (syncing && command.Focus !== undefined) return;
    // One browser frame can contain several edits. Only the last complete value matters.
    if (command.Replace !== undefined && commands.at(-1)?.Replace !== undefined) commands.pop();
    commands.push(command);
}

function editName(event) {
    if (event.target !== nameField || nameField.hidden) return;
    if (event.type === 'compositionstart') composing = true;
    if (event.type === 'compositionend') composing = false;
    if (!composing && !event.isComposing) enqueue({ Replace: nameField.value });
}

function create(hasPictures) {
    holdPicture();
    dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('aria-modal', 'true');
    dialog.tabIndex = -1;
    dialog.setAttribute('aria-labelledby', 'arcade-player-heading');
    const unseen = { width: '1px', height: '1px', clipPath: 'inset(50%)', overflow: 'hidden' };
    if (hasPictures) {
        // The box for letters lies over the canvas, so only the list beside it can be clipped. A page
        // takes this name to mean that the game draws finger-sized controls and needs no list.
        Object.assign(dialog.style, { position: 'fixed', width: '0', height: '0', inset: '0 auto auto 0', outline: 'none' });
        spoken = document.createElement('div');
        spoken.className = 'arcade-player-controls';
        Object.assign(spoken.style, { position: 'absolute', ...unseen });
        dialog.append(spoken);
    } else {
        Object.assign(dialog.style, { position: 'fixed', inset: '0 auto auto 0', ...unseen });
        spoken = dialog;
    }
    heading = document.createElement('h2');
    heading.id = 'arcade-player-heading';
    buttons = document.createElement('div');
    status = document.createElement('div');
    status.setAttribute('aria-atomic', 'true');
    status.id = 'player-menu-notice';
    nameField = document.createElement('input');
    nameField.autocomplete = 'off';
    nameField.spellcheck = false;
    nameField.setAttribute('autocorrect', 'off');
    nameField.enterKeyHint = 'next';
    nameField.addEventListener('focus', () => { enqueue({ Focus: 0 }); followKeyboard(); });
    nameField.addEventListener('blur', followKeyboard);
    nameField.setAttribute('aria-labelledby', heading.id);
    for (const type of ['compositionstart', 'compositionend', 'input']) {
        nameField.addEventListener(type, editName);
    }
    spoken.append(heading, nameField, buttons, status);
    canvas = document.getElementById('game-canvas');
    if (canvas) {
        canvas.after(dialog);
        // The windowing library focuses the canvas on every press and lets the page scroll to it, which
        // would move the drawn button out from under the finger before it lifts.
        canvas.focus = () => HTMLElement.prototype.focus.call(canvas, { preventScroll: true });
    }
    else document.body.append(dialog);
    // Leave the drawing surface available to the game's pointer hit testing.
    for (let branch = dialog; branch !== document.body; branch = branch.parentElement) {
        for (const sibling of branch.parentElement.children) {
            if (sibling === branch || sibling === canvas || sibling.inert) continue;
            sibling.inert = true;
            background.push(sibling);
        }
    }
    document.addEventListener('focusin', keepFocus);
    watchKeyboard(true);
    dialog.addEventListener('keydown', event => {
        if (event.isComposing) return;
        const editing = event.target === nameField;
        if (editing && composing) return;
        // Firefox also activates a focused button on modified Enter.
        if (!editing && event.key === 'Enter' && event.repeat) {
            event.preventDefault();
            return;
        }
        if (event.ctrlKey || event.metaKey || event.altKey) return;
        let command;
        const navigation = { w: "ArrowUp", s: "ArrowDown", a: "ArrowLeft", d: "ArrowRight" };
        const key = editing ? event.key : navigation[event.key.toLowerCase()] ?? event.key;
        switch (key) {
            case 'Tab': command = { Navigate: event.shiftKey ? -1 : 1 }; break;
            case 'Escape': command = 'Back'; break;
            case 'Enter': if (editing) command = 'Done'; break;
            case 'ArrowUp': command = isGrid ? { Move: [0, -1] } : { Navigate: -1 }; break;
            case 'ArrowDown': command = isGrid ? { Move: [0, 1] } : { Navigate: 1 }; break;
            case 'ArrowLeft': if (!editing) command = isGrid ? { Move: [-1, 0] } : { Adjust: -1 }; break;
            case 'ArrowRight': if (!editing) command = isGrid ? { Move: [1, 0] } : { Adjust: 1 }; break;
        }
        if (command) {
            event.preventDefault();
            if (!event.repeat) enqueue(command);
        }
    });
}

export function present_players(json) {
    const opening = !dialog;
    const view = JSON.parse(json);
    if (opening) create(view.has_pictures);
    syncing = true;
    if (heading.textContent !== view.heading || buttons.children.length !== view.labels.length) {
        // A new seat can have the same number of rows as the previous one.
        // Retire those buttons and any assistive actions aimed at them.
        commands = commands.filter(command => command.Press === undefined && command.Focus === undefined);
        buttons.replaceChildren();
        heading.textContent = view.heading;
    }
    isGrid = view.is_grid ?? false;
    nameField.hidden = view.name === null;
    nameField.autocapitalize = view.letters ? 'characters' : 'off';
    if (view.letters) nameField.maxLength = view.letters;
    else nameField.removeAttribute('maxlength');
    field = view.field ?? null;
    placeField();
    if (nameField.hidden) composing = false;
    // An earlier edit can reach the engine while the IME is composing the next word.
    if (!composing && !commands.some(command => command.Replace !== undefined) && nameField.value !== (view.name ?? '')) {
        nameField.value = view.name ?? '';
    }
    // Focus announces the initial instructions, saving screen and Continue.
    // Validation can change without a focus event, so announce it live.
    const notice = view.labels.length === 1;
    if (opening || status.textContent !== view.message) {
        const describe = !notice && (opening || view.labels.length === 0);
        if (describe) dialog.setAttribute('aria-describedby', status.id);
        else dialog.removeAttribute('aria-describedby');
        status.setAttribute('aria-live', describe || notice ? 'off' : 'polite');
        status.textContent = view.message;
    }
    view.labels.forEach((label, index) => {
        let button = buttons.children[index];
        if (!button) {
            button = document.createElement('button');
            button.type = 'button';
            button.addEventListener('click', () => button.isConnected && enqueue({ Press: index }));
            button.addEventListener('focus', () => button.isConnected && enqueue({ Focus: index }));
            buttons.append(button);
        }
        if (notice && view.message) button.setAttribute('aria-describedby', status.id);
        else button.removeAttribute('aria-describedby');
        button.hidden = index === 0 && view.name !== null;
        if (button.textContent !== label) button.textContent = label;
        const pressed = view.pressed?.[index] ?? null;
        if (pressed === null) button.removeAttribute('aria-pressed');
        else button.setAttribute('aria-pressed', String(pressed));
    });
    focused = !nameField.hidden && view.focus === 0 ? nameField : buttons.children[view.focus] ?? dialog;
    focused.focus({preventScroll:true});
    syncing = false;
    followKeyboard();
}

export function close_players() {
    watchKeyboard(false);
    document.removeEventListener('focusin', keepFocus);
    for (const sibling of background.splice(0)) sibling.inert = false;
    dialog?.remove();
    dialog = spoken = null;
    nameField = field = null;
    composing = false;
    commands = [];
    inView = '0,1';
    canvas?.focus({preventScroll:true});
    if (canvas) delete canvas.focus;
    canvas = focused = null;
}
