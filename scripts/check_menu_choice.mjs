// Speech depends on the order of the updates exposed to assistive technology.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

const modulePath = new URL('../crates/engine_core/src/game/menu_selection.js', import.meta.url);
const source = await readFile(modulePath, 'utf8');
const { announce_menu } = await import('data:text/javascript,' + encodeURIComponent(source));

test('the canvas retains its choice for focus and announces only changed selections live', () => {
    let current, status;
    let focused = true;
    const updates = [];
    function element() {
        const attributes = new Map();
        return Object.assign(new EventTarget(), {
            style: {},
            isConnected: true,
            getAttribute(name) { return attributes.get(name); },
            setAttribute(name, value) { attributes.set(name, value); },
            removeAttribute(name) { attributes.delete(name); },
            remove() { this.isConnected = false; },
        });
    }
    const canvas = element();
    canvas.setAttribute('aria-describedby', 'help');
    canvas.after = (description, region) => {
        current = description;
        status = region;
    };
    globalThis.window = new EventTarget();
    globalThis.document = {
        activeElement: canvas,
        hasFocus: () => focused,
        getElementById(id) { return id === 'game-canvas' ? canvas : null; },
        createElement() {
            const node = element();
            let text = '';
            Object.defineProperty(node, 'textContent', {
                get() { return text; },
                set(value) {
                    text = value;
                    if (node === status) updates.push(value);
                },
            });
            return node;
        },
    };
    announce_menu('');
    assert.equal(status, undefined);
    announce_menu('One player');
    assert.equal(canvas.getAttribute('aria-describedby'), 'help arcade-menu-choice');
    assert.equal(current.textContent, 'One player');
    assert.equal(status.getAttribute('aria-atomic'), 'true');
    assert.equal(status.getAttribute('aria-live'), 'polite');
    assert.deepEqual(updates, []);
    announce_menu('One player');
    announce_menu('Players');
    announce_menu('Players');
    assert.deepEqual(updates, ['Players']);

    canvas.dispatchEvent(new Event('blur'));
    document.activeElement = null;
    current.inert = true;
    announce_menu('');
    assert.equal(current.textContent, 'Players');
    current.inert = false;
    document.activeElement = canvas;
    announce_menu('Players');
    assert.deepEqual(updates, ['Players', '']);

    announce_menu('Settings');
    focused = false;
    window.dispatchEvent(new Event('blur'));
    assert.equal(current.textContent, 'Settings');
    assert.equal(status.textContent, '');
    announce_menu('Audio');
    assert.equal(current.textContent, 'Audio');
    focused = true;
    announce_menu('Audio');
    assert.deepEqual(updates, ['Players', '', 'Settings', '']);
    announce_menu('Music');
    announce_menu('');
    assert.equal(current.textContent, '');
    assert.deepEqual(updates.slice(-2), ['Music', '']);
    assert.equal(canvas.getAttribute('aria-describedby'), 'help arcade-menu-choice');
});
