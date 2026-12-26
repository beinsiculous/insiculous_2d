// Hidden DOM twin and polite live regions exposing canvas-drawn editor controls
// and status messages to assistive technology without adding extra tab stops.
let canvas, twinHost, focusLive, statusLive;
let latestControl = null;
let announcedKey = null;
let lastAnnouncedControlId = null;

function applyVisuallyHidden(node) {
    Object.assign(node.style, {
        position: 'fixed',
        top: '0',
        left: '0',
        width: '1px',
        height: '1px',
        clipPath: 'inset(50%)',
        overflow: 'hidden',
        whiteSpace: 'nowrap',
        pointerEvents: 'none',
        margin: '0',
        padding: '0',
        border: '0',
    });
}

function clearChildren(node) {
    while (node.firstChild) {
        node.removeChild(node.firstChild);
    }
}

function setDescribedBy(include) {
    if (!canvas || !twinHost) return;
    const ids = (canvas.getAttribute('aria-describedby') ?? '')
        .split(/\s+/)
        .filter((id) => id && id !== twinHost.id);
    if (include) ids.push(twinHost.id);
    if (ids.length > 0) {
        canvas.setAttribute('aria-describedby', ids.join(' '));
    } else {
        canvas.removeAttribute('aria-describedby');
    }
}

function refreshDescription() {
    const ids = canvas?.getAttribute('aria-describedby');
    if (!twinHost || !ids?.split(/\s+/).includes(twinHost.id)) return;
    canvas.removeAttribute('aria-describedby');
    canvas.setAttribute('aria-describedby', ids);
}

function isCanvasFocused() {
    return Boolean(canvas && document.hasFocus() && document.activeElement === canvas);
}

function controlKey(control) {
    return JSON.stringify(control);
}

function controlIdentity(control) {
    return `${control.panel}\0${control.name}\0${control.role}`;
}

function spokenUpdate(control, previousIdentity) {
    const identity = controlIdentity(control);
    if (
        previousIdentity === identity &&
        (control.role === 'textbox' || control.role === 'spinbutton')
    ) {
        const parts = [];
        if (control.value !== null && control.value !== undefined) {
            parts.push(control.value === '' ? 'empty' : control.value);
        }
        if (control.invalid) parts.push('invalid');
        if (parts.length > 0) return parts.join(', ');
    }
    return control.announcement;
}

function speakLive(region, text) {
    if (!region || !text) return;
    if (region.textContent === text) region.textContent = '';
    region.textContent = text;
}

function announceCurrentIfFocused(forceFull) {
    if (!latestControl || !isCanvasFocused()) return;
    const key = controlKey(latestControl);
    if (!forceFull && announcedKey === key) return;
    const text = forceFull
        ? latestControl.announcement
        : spokenUpdate(latestControl, lastAnnouncedControlId);
    speakLive(focusLive, text);
    announcedKey = key;
    lastAnnouncedControlId = controlIdentity(latestControl);
}

function handleBlur() {
    refreshDescription();
    if (focusLive?.textContent) focusLive.textContent = '';
    announcedKey = null;
    lastAnnouncedControlId = null;
}

function handleFocus() {
    announceCurrentIfFocused(true);
}

function ensureMounted() {
    if (canvas?.isConnected && twinHost?.isConnected && focusLive?.isConnected && statusLive?.isConnected) {
        return true;
    }
    canvas?.removeEventListener('blur', handleBlur);
    canvas?.removeEventListener('focus', handleFocus);
    window.removeEventListener('blur', handleBlur);
    window.removeEventListener('focus', handleFocus);
    twinHost?.remove();
    focusLive?.remove();
    statusLive?.remove();

    canvas = document.getElementById('game-canvas');
    if (!canvas) return false;

    twinHost = document.createElement('span');
    twinHost.id = 'editor-focus-twin';
    applyVisuallyHidden(twinHost);

    focusLive = document.createElement('span');
    focusLive.id = 'editor-focus-live';
    focusLive.setAttribute('role', 'status');
    focusLive.setAttribute('aria-live', 'polite');
    focusLive.setAttribute('aria-atomic', 'true');
    applyVisuallyHidden(focusLive);

    statusLive = document.createElement('span');
    statusLive.id = 'editor-focus-status-live';
    statusLive.setAttribute('role', 'status');
    statusLive.setAttribute('aria-live', 'polite');
    statusLive.setAttribute('aria-atomic', 'true');
    applyVisuallyHidden(statusLive);

    canvas.after(twinHost, focusLive, statusLive);
    canvas.addEventListener('blur', handleBlur);
    canvas.addEventListener('focus', handleFocus);
    window.addEventListener('blur', handleBlur);
    window.addEventListener('focus', handleFocus);
    return true;
}

function requiredParentRole(role) {
    if (role === 'treeitem') return 'tree';
    if (role === 'tab') return 'tablist';
    if (role === 'menuitem') return 'menu';
    return null;
}

function renderTwin(control) {
    if (!twinHost) return;
    clearChildren(twinHost);
    if (!control) {
        setDescribedBy(false);
        return;
    }
    const widget = document.createElement('span');
    widget.setAttribute('role', control.role);
    widget.setAttribute('tabindex', '-1');
    const labelName = control.name || control.panel || control.role;
    const accessibleLabel = control.panel && control.name
        ? `${control.panel}: ${control.name}`
        : labelName;
    widget.setAttribute('aria-label', accessibleLabel);
    if (control.disabled) widget.setAttribute('aria-disabled', 'true');
    if (control.invalid) widget.setAttribute('aria-invalid', 'true');
    if (control.checked !== null && control.checked !== undefined) {
        widget.setAttribute('aria-checked', String(control.checked));
    }
    if (control.expanded !== null && control.expanded !== undefined) {
        widget.setAttribute('aria-expanded', String(control.expanded));
    }
    if (control.selected !== null && control.selected !== undefined) {
        widget.setAttribute('aria-selected', String(control.selected));
    }
    if (control.role === 'spinbutton' && control.value !== null && control.value !== undefined) {
        widget.setAttribute('aria-valuetext', control.value);
        const numeric = Number.parseFloat(control.value);
        if (Number.isFinite(numeric)) widget.setAttribute('aria-valuenow', String(numeric));
    }
    widget.textContent = control.announcement;

    const parentRole = requiredParentRole(control.role);
    if (parentRole) {
        const container = document.createElement('span');
        container.setAttribute('role', parentRole);
        container.setAttribute('aria-label', control.panel || parentRole);
        container.appendChild(widget);
        twinHost.appendChild(container);
    } else {
        twinHost.appendChild(widget);
    }
    setDescribedBy(true);
}

function deliverStatus(items) {
    if (!Array.isArray(items) || items.length === 0 || !statusLive) return;
    const hasErrorRegion = Boolean(document.getElementById('editor-status'));
    const hasSaveRegion = Boolean(document.getElementById('save-status-announcement'));
    const focused = isCanvasFocused();
    const lines = [];
    for (const item of items) {
        if (!item || !item.text) continue;
        if (item.is_error && hasErrorRegion) continue;
        if (
            !item.is_error &&
            hasSaveRegion &&
            (item.text === 'Scene saved' || item.text === 'Scene loaded')
        ) {
            continue;
        }
        if (item.is_error || focused) {
            lines.push(item.text);
        }
    }
    if (lines.length > 0) {
        speakLive(statusLive, lines.join('\n'));
    }
}

export function sync_editor_focus(payloadJson) {
    if (!payloadJson) {
        if (!twinHost) return;
        latestControl = null;
        announcedKey = null;
        lastAnnouncedControlId = null;
        renderTwin(null);
        if (focusLive?.textContent) focusLive.textContent = '';
        return;
    }
    let payload;
    try {
        payload = JSON.parse(payloadJson);
    } catch {
        return;
    }
    const control = payload.control ?? null;
    const status = Array.isArray(payload.status) ? payload.status : [];
    if (!control && status.length === 0 && !twinHost) return;
    if (!ensureMounted()) return;

    const previousKey = latestControl ? controlKey(latestControl) : null;
    const nextKey = control ? controlKey(control) : null;
    if (nextKey !== previousKey) {
        latestControl = control;
        renderTwin(control);
        if (!control) {
            announcedKey = null;
            lastAnnouncedControlId = null;
            if (focusLive?.textContent) focusLive.textContent = '';
        } else {
            announceCurrentIfFocused(false);
        }
    }
    deliverStatus(status);
}
