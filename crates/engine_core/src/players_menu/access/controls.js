// The canvas draws the focus ring. Browser controls expose the same rows to assistive technology.
let dialog, heading, buttons, nameField, status;
let commands = [];
let syncing = false;
let composing = false;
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

export function clear_player_input() { commands = []; }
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

function create() {
    holdPicture();
    dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('aria-modal', 'true');
    dialog.tabIndex = -1;
    dialog.setAttribute('aria-labelledby', 'arcade-player-heading');
    Object.assign(dialog.style, {
        position: 'fixed', width: '1px', height: '1px', inset: '0 auto auto 0',
        clipPath: 'inset(50%)', overflow: 'hidden',
    });
    heading = document.createElement('h2');
    heading.id = 'arcade-player-heading';
    buttons = document.createElement('div');
    status = document.createElement('div');
    status.setAttribute('aria-atomic', 'true');
    status.id = 'player-menu-notice';
    nameField = document.createElement('input');
    nameField.autocomplete = 'off';
    nameField.addEventListener('focus', () => enqueue({ Focus: 0 }));
    nameField.setAttribute('aria-labelledby', heading.id);
    for (const type of ['compositionstart', 'compositionend', 'input']) {
        nameField.addEventListener(type, editName);
    }
    dialog.append(heading, nameField, buttons, status);
    canvas = document.getElementById('game-canvas');
    if (canvas) canvas.after(dialog);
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
            case 'ArrowUp': command = { Navigate: -1 }; break;
            case 'ArrowDown': command = { Navigate: 1 }; break;
            case 'ArrowLeft': if (!editing) command = { Adjust: -1 }; break;
            case 'ArrowRight': if (!editing) command = { Adjust: 1 }; break;
        }
        if (command) {
            event.preventDefault();
            if (!event.repeat) enqueue(command);
        }
    });
}

export function present_players(json) {
    const opening = !dialog;
    if (opening) create();
    const view = JSON.parse(json);
    syncing = true;
    if (heading.textContent !== view.heading || buttons.children.length !== view.labels.length) {
        // A new seat can have the same number of rows as the previous one.
        // Retire those buttons and any assistive actions aimed at them.
        commands = commands.filter(command => command.Press === undefined && command.Focus === undefined);
        buttons.replaceChildren();
        heading.textContent = view.heading;
    }
    nameField.hidden = view.name === null;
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
    });
    focused = !nameField.hidden && view.focus === 0 ? nameField : buttons.children[view.focus] ?? dialog;
    focused.focus({preventScroll:true});
    syncing = false;
}

export function close_players() {
    document.removeEventListener('focusin', keepFocus);
    for (const sibling of background.splice(0)) sibling.inert = false;
    dialog?.remove();
    dialog = null;
    nameField = null;
    composing = false;
    clear_player_input();
    canvas?.focus({preventScroll:true});
    canvas = focused = null;
}
