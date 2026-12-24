// Keep the current choice available to review without adding another tab stop.
let canvas, current, status;

// Browsers can cache a hidden description across a tab change or when its
// text is cleared. Refresh the relationship without dropping the host's IDs.
function refreshDescription() {
    const ids = canvas?.getAttribute('aria-describedby');
    if (!ids?.split(/\s+/).includes(current.id)) return;
    canvas.removeAttribute('aria-describedby');
    canvas.setAttribute('aria-describedby', ids);
}

function leave() {
    refreshDescription();
    if (status?.textContent) status.textContent = '';
}

export function announce_menu(label) {
    if (!label && !current) return;
    if (!canvas?.isConnected || !current?.isConnected || !status?.isConnected) {
        canvas?.removeEventListener('blur', leave);
        current?.remove();
        status?.remove();
        canvas = document.getElementById('game-canvas');
        if (!canvas) return;
        current = document.createElement('span');
        current.id = 'arcade-menu-choice';
        current.hidden = true;
        const described = (canvas.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean);
        if (!described.includes(current.id)) canvas.setAttribute('aria-describedby', [...described, current.id].join(' '));
        status = document.createElement('span');
        status.id = 'arcade-menu-live';
        status.setAttribute('aria-atomic', 'true');
        status.setAttribute('aria-live', 'polite');
        Object.assign(status.style, {
            position: 'absolute', width: '1px', height: '1px',
            clipPath: 'inset(50%)', overflow: 'hidden',
        });
        current.textContent = label;
        canvas.after(current, status);
        window.addEventListener('blur', leave);
        canvas.addEventListener('blur', leave);
    }
    // Players suspends this region. Keep its last choice for the instant
    // when the dialog restores focus, before the next game frame runs.
    if (current.inert || current.textContent === label) return;
    current.textContent = label;
    if (!label) refreshDescription();
    // Focus speaks the description. Only navigation needs a live update.
    if (document.hasFocus() && document.activeElement === canvas) status.textContent = label;
}
