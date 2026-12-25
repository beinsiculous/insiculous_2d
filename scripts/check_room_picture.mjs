// Run with node --test scripts/check_room_picture.mjs.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

const controls = new URL('../crates/engine_core/src/players_menu/access/controls.js', import.meta.url);
const source = await readFile(controls, 'utf8');
const { watch_picture, sharing_picture, picture_allowed, frame_presented, present_players, close_players } =
    await import('data:text/javascript,' + encodeURIComponent(source));

const paints = new Map();
let nextPaint = 0;
globalThis.requestAnimationFrame = callback => {
    const ticket = nextPaint++;
    paints.set(ticket, callback);
    return ticket;
};
globalThis.cancelAnimationFrame = ticket => paints.delete(ticket);
function paint() {
    for (const callback of paints.values()) callback();
    paints.clear();
}

class Element extends EventTarget {
    children = [];
    style = {};
    setAttribute() {}
    removeAttribute() {}
    focus() {}
    append(...children) {
        for (const child of children) child.parentElement = this;
        this.children.push(...children);
    }
    replaceChildren() { this.children = []; }
    remove() { this.parentElement.children = []; }
}

globalThis.document = Object.assign(new EventTarget(), {
    createElement: () => new Element(),
    getElementById: () => null,
    body: new Element(),
});

function open() {
    present_players(JSON.stringify({
        labels: ['P1', 'Local name'], heading: 'Players', name: null, focus: 0, message: '',
    }));
}

test('starting or resuming a room waits for a newly drawn public canvas', () => {
    const events = [];
    assert.equal(sharing_picture(), false);
    watch_picture(enabled => events.push(enabled));
    assert.equal(sharing_picture(), true);
    assert.equal(picture_allowed(), false);
    paint();
    assert.deepEqual(events, [false]);
    frame_presented();
    open();
    paint();
    frame_presented();
    paint();
    assert.deepEqual(events, [false, false]);
    close_players();
    paint();
    frame_presented();
    frame_presented();
    paint();
    assert.equal(events.at(-1), false);
    frame_presented();
    assert.equal(events.at(-1), false);
    paint();
    assert.equal(events.at(-1), true);
    assert.equal(picture_allowed(), true);
    open();
    assert.equal(picture_allowed(), false);
    assert.equal(events.at(-1), false);
    watch_picture(undefined);
    assert.equal(sharing_picture(), false);
    close_players();
});

test('closing a room cancels the pending reveal even if a new room opens immediately', () => {
    open();
    const first = [];
    const second = [];
    watch_picture(enabled => first.push(enabled));
    frame_presented();
    paint();
    assert.deepEqual(first, [false]);
    close_players();
    frame_presented();
    watch_picture(undefined);
    watch_picture(enabled => second.push(enabled));
    paint();
    assert.deepEqual(second, [false]);
    assert.equal(first.includes(true), false);
    frame_presented();
    paint();
    frame_presented();
    paint();
    assert.deepEqual(second, [false, true]);
    watch_picture(undefined);
});

function present() {
    frame_presented();
    paint();
}

test('a backgrounded tab cancels a pending reveal and waits for fresh public frames', () => {
    const events = [];
    const visibility = hidden => {
        document.hidden = hidden;
        document.dispatchEvent(new Event('visibilitychange'));
    };
    watch_picture(value => events.push(value));
    present();
    frame_presented();
    visibility(true);
    assert.equal(paints.size, 0);
    present();
    present();
    visibility(false);
    present();
    assert.equal(events.includes(true), false);
    assert.equal(picture_allowed(), false);
    present();
    assert.equal(picture_allowed(), true);
    assert.equal(events.at(-1), true);
    visibility(true);
    assert.equal(picture_allowed(), false);
    assert.equal(events.at(-1), false);
    open();
    close_players();
    present();
    visibility(false);
    present();
    assert.equal(events.at(-1), false);
    present();
    assert.equal(events.at(-1), true);
    watch_picture(undefined);
    assert.equal(picture_allowed(), false);
    const count = events.length;
    visibility(true);
    visibility(false);
    assert.equal(events.length, count);
});

test('a failing host cannot stop editing or strand the next host', () => {
    let blocked = true;
    const events = [];
    watch_picture(value => {
        if (blocked) throw new Error('listener failure');
        events.push(value);
    });
    present();
    present();
    blocked = false;
    present();
    present();
    assert.deepEqual(events, [true]);
    blocked = true;
    open();
    assert.equal(sharing_picture(), true);
    close_players();
    watch_picture(value => events.push(value));
    present();
    present();
    assert.deepEqual(events, [true, false, true]);
    watch_picture(() => { throw new Error('listener failure'); });
    watch_picture(undefined);
    assert.equal(sharing_picture(), false);
    assert.equal(paints.size, 0);
});

test('a subscription installed during a presentation cannot authorize its queued HUD', () => {
    const events = [];
    watch_picture(value => events.push(value));
    frame_presented();
    frame_presented();
    paint();
    paint();
    assert.deepEqual(events, [false]);
    frame_presented();
    open();
    paint();
    assert.equal(events.includes(true), false);
    close_players();
    present();
    present();
    assert.equal(events.at(-1), true);
    watch_picture(undefined);
});
