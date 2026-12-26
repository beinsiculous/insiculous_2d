// Verify the hidden DOM twin, required ARIA parent containers, blur/refocus
// replay, and non-duplicating status live regions in editor_focus.js.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

const modulePath = new URL('../crates/engine_core/src/game/editor_focus.js', import.meta.url);
const source = await readFile(modulePath, 'utf8');

async function loadFreshModule() {
    return import('data:text/javascript,' + encodeURIComponent(source + `\n// ${Math.random()}`));
}

function createFakeDom({ hasErrorStatus = false, hasSaveStatus = false } = {}) {
    let focused = true;
    const focusAnnouncements = [];
    const statusAnnouncements = [];
    const mounted = [];

    function makeNode() {
        const attributes = new Map();
        const children = [];
        let text = '';
        const node = Object.assign(new EventTarget(), {
            id: '',
            style: {},
            isConnected: true,
            children,
            getAttribute(name) { return attributes.get(name); },
            setAttribute(name, value) { attributes.set(name, String(value)); },
            removeAttribute(name) { attributes.delete(name); },
            appendChild(child) {
                children.push(child);
                return child;
            },
            removeChild(child) {
                const index = children.indexOf(child);
                if (index >= 0) children.splice(index, 1);
                return child;
            },
            remove() { this.isConnected = false; },
        });
        Object.defineProperty(node, 'firstChild', {
            get() { return children[0] ?? null; },
        });
        Object.defineProperty(node, 'textContent', {
            get() { return text; },
            set(value) {
                text = String(value);
                if (node.id === 'editor-focus-live') focusAnnouncements.push(text);
                if (node.id === 'editor-focus-status-live') statusAnnouncements.push(text);
            },
        });
        return node;
    }

    const canvas = makeNode();
    canvas.id = 'game-canvas';
    canvas.setAttribute('aria-describedby', 'help');
    canvas.after = (...nodes) => {
        mounted.length = 0;
        mounted.push(...nodes);
    };

    const extraElements = new Map();
    if (hasErrorStatus) extraElements.set('editor-status', makeNode());
    if (hasSaveStatus) extraElements.set('save-status-announcement', makeNode());

    globalThis.window = new EventTarget();
    globalThis.document = {
        activeElement: canvas,
        hasFocus: () => focused,
        getElementById(id) {
            if (id === 'game-canvas') return canvas;
            return extraElements.get(id) ?? null;
        },
        createElement() {
            return makeNode();
        },
    };

    return {
        canvas,
        mounted,
        focusAnnouncements,
        statusAnnouncements,
        setWindowFocused(value) { focused = value; },
        setActiveElement(element) { globalThis.document.activeElement = element; },
    };
}

test('DOM twin exposes structured ARIA roles, required parents, and preserves aria-describedby', async () => {
    const dom = createFakeDom();
    const { sync_editor_focus } = await loadFreshModule();

    // TreeItem wraps inside role="tree" with an accessible name.
    sync_editor_focus(JSON.stringify({
        control: {
            panel: 'Hierarchy',
            name: 'Player',
            role: 'treeitem',
            value: null,
            checked: null,
            expanded: true,
            selected: true,
            disabled: false,
            invalid: false,
            state: 'row 1 of 3',
            announcement: 'Hierarchy, Player, tree item, expanded, selected, row 1 of 3',
        },
        status: [],
    }));

    assert.equal(dom.canvas.getAttribute('aria-describedby'), 'help editor-focus-twin');
    const [twinHost] = dom.mounted;
    assert.equal(twinHost.children.length, 1);
    const treeContainer = twinHost.children[0];
    assert.equal(treeContainer.getAttribute('role'), 'tree');
    assert.equal(treeContainer.getAttribute('aria-label'), 'Hierarchy');
    const item = treeContainer.children[0];
    assert.equal(item.getAttribute('role'), 'treeitem');
    assert.equal(item.getAttribute('tabindex'), '-1');
    assert.equal(item.getAttribute('aria-label'), 'Hierarchy: Player');
    assert.equal(item.getAttribute('aria-expanded'), 'true');
    assert.equal(item.getAttribute('aria-selected'), 'true');
    assert.equal(dom.focusAnnouncements.at(-1), 'Hierarchy, Player, tree item, expanded, selected, row 1 of 3');

    // Spinbutton sets aria-valuetext, finite aria-valuenow, and aria-invalid, and
    // editing the same field speaks a concise value update.
    sync_editor_focus(JSON.stringify({
        control: {
            panel: 'Inspector',
            name: 'Transform · Position X',
            role: 'spinbutton',
            value: '12.50',
            checked: null,
            expanded: null,
            selected: null,
            disabled: false,
            invalid: false,
            state: 'editing',
            announcement: 'Inspector, Transform · Position X, number field, 12.50, editing',
        },
        status: [],
    }));
    const spin = twinHost.children[0];
    assert.equal(spin.getAttribute('role'), 'spinbutton');
    assert.equal(spin.getAttribute('aria-valuetext'), '12.50');
    assert.equal(spin.getAttribute('aria-valuenow'), '12.5');
    assert.equal(dom.focusAnnouncements.at(-1), 'Inspector, Transform · Position X, number field, 12.50, editing');

    sync_editor_focus(JSON.stringify({
        control: {
            panel: 'Inspector',
            name: 'Transform · Position X',
            role: 'spinbutton',
            value: 'abc',
            checked: null,
            expanded: null,
            selected: null,
            disabled: false,
            invalid: true,
            state: 'editing',
            announcement: 'Inspector, Transform · Position X, number field, abc, invalid, editing',
        },
        status: [],
    }));
    const invalidSpin = twinHost.children[0];
    assert.equal(invalidSpin.getAttribute('aria-invalid'), 'true');
    assert.equal(invalidSpin.getAttribute('aria-valuenow'), undefined);
    assert.equal(dom.focusAnnouncements.at(-1), 'abc, invalid');

    // Clearing removes the twin child and cleans up aria-describedby.
    sync_editor_focus('');
    assert.equal(twinHost.children.length, 0);
    assert.equal(dom.canvas.getAttribute('aria-describedby'), 'help');
});

test('blur clears live speech and refocus replays the current or background-updated control', async () => {
    const dom = createFakeDom();
    const { sync_editor_focus } = await loadFreshModule();

    const play = {
        panel: 'Conductor',
        name: 'Play',
        role: 'button',
        value: null,
        checked: null,
        expanded: null,
        selected: null,
        disabled: false,
        invalid: false,
        state: 'Playhead bar 1',
        announcement: 'Conductor, Play, button, Playhead bar 1',
    };
    const stop = {
        ...play,
        name: 'Stop',
        announcement: 'Conductor, Stop, button, Playhead bar 1',
    };

    sync_editor_focus(JSON.stringify({ control: play, status: [] }));
    assert.deepEqual(dom.focusAnnouncements, [play.announcement]);

    // Blur canvas -> live region clears. Refocus same control -> replays!
    dom.setActiveElement(null);
    dom.canvas.dispatchEvent(new Event('blur'));
    assert.equal(dom.focusAnnouncements.at(-1), '');

    dom.setActiveElement(dom.canvas);
    dom.canvas.dispatchEvent(new Event('focus'));
    assert.equal(dom.focusAnnouncements.at(-1), play.announcement);

    // Control changes while window is unfocused -> cached in twin, spoken on return.
    dom.setWindowFocused(false);
    globalThis.window.dispatchEvent(new Event('blur'));
    sync_editor_focus(JSON.stringify({ control: stop, status: [] }));
    assert.equal(dom.focusAnnouncements.at(-1), '');

    dom.setWindowFocused(true);
    globalThis.window.dispatchEvent(new Event('focus'));
    assert.equal(dom.focusAnnouncements.at(-1), stop.announcement);
});

test('status delivery skips page-owned error/save regions on playground and speaks all on game-in-editor', async () => {
    // Playground page with #editor-status and #save-status-announcement:
    const playgroundDom = createFakeDom({ hasErrorStatus: true, hasSaveStatus: true });
    const playgroundMod = await loadFreshModule();
    playgroundMod.sync_editor_focus(JSON.stringify({
        control: null,
        status: [
            { revision: 1, text: 'Error: Missing author', is_error: true },
            { revision: 2, text: 'Scene saved', is_error: false },
            { revision: 3, text: 'Showing Track 1', is_error: false },
        ],
    }));
    assert.deepEqual(playgroundDom.statusAnnouncements, ['Showing Track 1']);

    // Game-in-editor page without #editor-status: speaks errors and info together.
    const gameEditorDom = createFakeDom({ hasErrorStatus: false, hasSaveStatus: false });
    const gameEditorMod = await loadFreshModule();
    gameEditorMod.sync_editor_focus(JSON.stringify({
        control: null,
        status: [
            { revision: 1, text: 'Error: First failure', is_error: true },
            { revision: 2, text: 'Error: Second failure', is_error: true },
        ],
    }));
    assert.deepEqual(gameEditorDom.statusAnnouncements, ['Error: First failure\nError: Second failure']);
});
