// Run with node scripts/check_player_focus.mjs [chromium|firefox] using the site's Playwright.
// Outside the working set, set PLAYWRIGHT_FROM to the absolute path of a package.json
// whose project has Playwright and both browser binaries installed.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";

const require = createRequire(process.env.PLAYWRIGHT_FROM ?? new URL("../../insiculous_web/package.json", import.meta.url));
const browsers = require("playwright");
const name = process.argv[2] ?? "chromium";
const source = await readFile(new URL("../crates/engine_core/src/players_menu/access/controls.js", import.meta.url), "utf8");
const browser = await browsers[name].launch();
try {
    const page = await browser.newPage();
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.setContent('<canvas id="game-canvas" tabindex="0"></canvas><button>Outside</button>');
    await page.evaluate(async code => {
        window.controls = await import("data:text/javascript," + encodeURIComponent(code));
    }, source);
    const show = (focus, name = null, message = "", labels) => page.evaluate(({ focus, name, message, labels }) => {
        window.controls.present_players(JSON.stringify({
            heading: name === null ? "Delete player?" : "Name",
            labels: labels ?? (name === null ? ["Cancel", "Confirm"] : ["Name", "Use name"]),
            name, focus, message,
        }));
    }, { focus, name, message, labels });
    const active = () => page.evaluate(() => document.activeElement.value || document.activeElement.textContent);
    const read = () => page.evaluate(() => window.controls.next_player_command());
    const canvas = page.locator("canvas");
    for (const [index, label] of ["Cancel", "Confirm", "Clover"].entries()) {
        await show(index % 2, index === 2 ? label : null);
        assert.equal(await active(), label);
        await canvas.click();
        assert.equal(await active(), label);
        // The engine hit-tests the canvas itself. A queued row here would redirect that click.
        assert.equal(await read(), undefined);
    }
    // A page shows a list's own buttons where the drawn ones are too small for a finger.
    assert.equal(await page.locator("[role=dialog] > div > button").count(), 2);
    assert.equal(await page.locator(".arcade-player-controls").count(), 0);
    await show(0);
    await page.getByRole("button", { name: "Confirm" }).focus();
    await canvas.click();
    assert.equal(await active(), "Cancel");
    assert.deepEqual(JSON.parse(await read()), { Focus: 1 });
    assert.equal(await read(), undefined);
    await show(1);
    await page.keyboard.down("Enter");
    await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    assert.deepEqual(JSON.parse(await read()), { Press: 1 });
    assert.equal(await read(), undefined);
    for (const modifier of ["Control", "Meta", "Alt", "Shift"]) {
        await page.keyboard.down(modifier);
        await page.keyboard.down("Enter");
        // Some browsers leave the first modified press to a shortcut.
        const first = await read();
        if (first !== undefined) assert.deepEqual(JSON.parse(first), { Press: 1 });
        await page.keyboard.down("Enter");
        await page.keyboard.up("Enter");
        await page.keyboard.up(modifier);
        assert.equal(await read(), undefined, modifier);
    }
    for (const shortcut of ["Control+d", "Meta+d", "Alt+ArrowLeft", "Control+s", "Control+a"]) {
        await page.keyboard.press(shortcut);
        assert.equal(await read(), undefined, shortcut);
    }
    await page.keyboard.press("d");
    assert.deepEqual(JSON.parse(await read()), { Adjust: 1 });

    await show(0, "Sun");
    const field = page.getByRole("textbox");
    await field.evaluate(input => {
        input.dispatchEvent(new CompositionEvent("compositionstart"));
        input.value = "Sun Wok";
        input.dispatchEvent(new InputEvent("input", { isComposing: true }));
    });
    await show(0, "Sun ", "Keep typing");
    assert.equal(await field.inputValue(), "Sun Wok");
    assert.equal(await read(), undefined);
    await field.evaluate(input => input.dispatchEvent(new CompositionEvent("compositionend")));
    assert.deepEqual(JSON.parse(await read()), { Replace: "Sun Wok" });
    await show(0, "Sun Wok");
    await field.evaluate(input => input.dispatchEvent(new CompositionEvent("compositionstart")));
    await show(0);
    await show(0, "Clove");
    assert.equal(await field.inputValue(), "Clove");
    const previous = await field.elementHandle();
    await page.evaluate(() => window.controls.close_players());
    await show(0, "Clove");
    await previous.evaluate(input => {
        input.dispatchEvent(new CompositionEvent("compositionstart"));
        input.dispatchEvent(new CompositionEvent("compositionend"));
        input.dispatchEvent(new InputEvent("input"));
    });
    assert.equal(await read(), undefined);
    await previous.dispose();
    await page.getByRole("textbox").evaluate(field => {
        field.addEventListener("focus", () => {
            field.value = "Clover";
            field.dispatchEvent(new CompositionEvent("compositionend"));
        }, { once: true });
    });
    await canvas.click();
    assert.deepEqual(JSON.parse(await read()), { Replace: "Clover" });
    assert.equal(await read(), undefined);
    const dialog = page.getByRole("dialog");
    const notice = dialog.locator("#player-menu-notice");
    const description = async (control) => {
        const id = await control.getAttribute("aria-describedby");
        return id ? page.locator("#" + id).innerText() : null;
    };
    await show(0, "Clover", "Choose a name");
    await show(0, "Clover", "Use 1–16 letters");
    assert.equal(await active(), "Clover");
    assert.equal(await notice.innerText(), "Use 1–16 letters");
    assert.equal(await notice.getAttribute("aria-live"), "polite");
    assert.equal(await description(dialog), null);
    await show(0, null, "Delete player?");
    assert.equal(await notice.innerText(), "Delete player?");
    assert.equal(await notice.getAttribute("aria-live"), "polite");
    assert.equal(await description(dialog), null);
    assert.equal(await active(), "Cancel");
    await show(0, null, "Saving", []);
    assert.equal(await description(dialog), "Saving");
    assert.equal(await notice.getAttribute("aria-live"), "off");
    await show(0, null, "Session only", ["Continue"]);
    assert.equal(await description(dialog), null);
    assert.equal(await description(dialog.getByRole("button", { name: "Continue" })), "Session only");
    assert.equal(await notice.innerText(), "Session only");
    assert.equal(await notice.getAttribute("aria-live"), "off");
    await page.evaluate(() => window.controls.close_players());
    await show(0, null, "Session only");
    assert.equal(await description(dialog), "Session only");
    assert.equal(await notice.getAttribute("aria-live"), "off");
    await page.evaluate(() => window.controls.close_players());
    assert.equal(await page.evaluate(() => document.activeElement.id), "game-canvas");
    assert.equal(await page.getByRole("button", { name: "Outside" }).evaluate(button => button.inert), false);
    // The picture screens: a box for letters laid over the drawn one, arrows that point, and choices
    // that say whether they are on.
    await page.evaluate(() => {
        window.controls.close_players();
        document.querySelector("canvas").style.cssText = "display:block;width:300px;height:400px;margin:40px 0 1200px 20px";
        const view = Object.assign(new EventTarget(), { offsetTop: 0, height: innerHeight, scale: 1 });
        Object.defineProperty(window, "visualViewport", { value: view, configurable: true });
        window.keyboardUp = height => { view.height = height; view.dispatchEvent(new Event("resize")); };
        const coarse = window.matchMedia;
        window.matchMedia = query => query === "(pointer: coarse)" ? { matches: true } : coarse.call(window, query);
        window.pictures = change => window.controls.present_players(JSON.stringify({
            heading: "Your letters", labels: ["Your letters", "Next", "Color"], pressed: [null, null, false],
            name: "A", focus: 0, message: "", field: [0.1, 0.5, 0.8, 0.2], letters: 3, is_grid: true, has_pictures: true, ...change,
        }));
        window.pictures();
    });
    assert.equal(await page.locator('[role=dialog] > .arcade-player-controls button').count(), 3);
    while (await read() !== undefined) { /* What opening queued is not under test. */ }
    const letters = page.getByRole("textbox");
    const box = await letters.boundingBox();
    const picture = await canvas.boundingBox();
    for (const [edge, expected] of Object.entries({ x: picture.x + 30, y: picture.y + 200, width: 240, height: 80 })) {
        assert.ok(Math.abs(box[edge] - expected) < 1, `${edge}: ${box[edge]} and not ${expected}`);
    }
    assert.equal(await letters.getAttribute("maxlength"), "3");
    await page.evaluate(() => window.scrollBy(0, 30));
    await page.waitForFunction(() => Math.abs(document.querySelector("input").getBoundingClientRect().top - document.querySelector("canvas").getBoundingClientRect().top - 200) < 1);
    await page.keyboard.press("ArrowDown");
    assert.deepEqual(JSON.parse(await read()), { Move: [0, 1] });
    assert.equal(await page.getByRole("button", { name: "Color" }).getAttribute("aria-pressed"), "false");
    assert.equal(await page.getByRole("button", { name: "Next" }).getAttribute("aria-pressed"), null);
    // A press on a canvas that is partly out of view leaves the page where it is.
    const scrolled = await page.evaluate(() => {
        const canvas = document.querySelector("canvas");
        window.scrollTo(0, canvas.getBoundingClientRect().top + scrollY + 100);
        const before = scrollY;
        canvas.focus();
        return [before, scrollY];
    });
    assert.equal(scrolled[0], scrolled[1]);
    assert.ok(scrolled[0] > 0);
    await page.evaluate(() => window.scrollTo(0, 0));
    // A phone's keyboard comes up, and goes when the box is left.
    await page.evaluate(() => window.keyboardUp(200));
    const { InView: [top, bottom] } = JSON.parse(await read());
    assert.ok(top === 0 && Math.abs(bottom - 0.5) < 0.05, `half the canvas is left: ${top} to ${bottom}`);
    assert.equal(await read(), undefined);
    await page.evaluate(() => window.pictures({ heading: "Pick your color", name: null, field: null, focus: 1 }));
    assert.deepEqual(JSON.parse(await read()), { InView: [0, 1] });
    assert.equal(await active(), "Next");

    assert.deepEqual(errors, []);
    console.log(name, "passed canvas focus restoration, field entry, announcements, keyboard activation and close");
} finally {
    await browser.close();
}
