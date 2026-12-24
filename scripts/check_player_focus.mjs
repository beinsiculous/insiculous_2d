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
    assert.deepEqual(errors, []);
    console.log(name, "passed canvas focus restoration, field entry, announcements, keyboard activation and close");
} finally {
    await browser.close();
}
