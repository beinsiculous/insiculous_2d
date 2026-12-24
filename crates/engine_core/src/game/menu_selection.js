// Describe the focused canvas without inserting a stop in the page's Tab order.
let canvas, status;
export function announce_menu(label) {
    if (!label && !status) return;
    if (!canvas?.isConnected || !status?.isConnected) {
        status?.remove();
        canvas = document.getElementById('game-canvas');
        if (!canvas) return;
        status = document.createElement('span');
        status.id = 'arcade-menu-choice';
        status.setAttribute('role', 'status');
        Object.assign(status.style, {
            position: 'absolute', width: '1px', height: '1px',
            clipPath: 'inset(50%)', overflow: 'hidden',
        });
        canvas.after(status);
        const descriptions = canvas.getAttribute('aria-describedby')?.split(/\s+/) ?? [];
        if (!descriptions.includes(status.id)) {
            canvas.setAttribute('aria-describedby', [...descriptions, status.id].join(' '));
        }
    }
    const live = document.activeElement === canvas ? 'polite' : 'off';
    if (status.getAttribute('aria-live') !== live) status.setAttribute('aria-live', live);
    if (status.textContent !== label) status.textContent = label;
}
