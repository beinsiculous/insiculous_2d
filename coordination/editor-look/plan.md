# Editor look — a visual polish pass over the native editor

Status: BUILT 2026-12-23. The plan settled after one Codex round (four findings, all accepted; F1 without its stacking half —
`review/editor-look/rebuttal-1.md`). Tracking issue and results are at the foot.

Captures: `screenshots/before-{100,150}/` — 1280×800, `editor_demo` debug build with `editor,harness`,
eight states each (`1-empty`, `2-entity`, `3-menu`, `4-assets`, `5-conductor`, `6-console`,
`7-playing`, `8-chat`). No code had changed when they were taken.

## What is wrong, worst first

| # | defect | seen in | source |
|---|---|---|---|
| 1 | Inspector labels, axis badges and headings ride ~12 px above the controls they name, so "Rotation" reads as Position's label. The text API takes a baseline; the rows pass the row's top. The remove [X] hangs below its heading for the same reason. | 2-entity | `editor/src/field_widgets.rs`, `composite_rows.rs`, `text_field.rs`, `editable_inspector.rs` |
| 2 | Values spill out of their fields: `-100.00` over the Y field, the texture path past the panel and the window, `1.00` past the colour boxes. | 2-entity | `field_style.rs` (120 px label column), `composite_rows.rs`, `ui/src/context/edit_field.rs` |
| 3 | Menus are stacks of grey buttons: bordered, centred labels, a shortcut hint at about 1.5:1, `>` typed into the label. The menu bar is five more boxed buttons with guessed widths. | 3-menu, all | `menu/mod.rs`, `menu/dropdown.rs` |
| 4 | Cyan means nothing: chevrons, component names, folder icons, version, song headings and the focus ring all wear it, while selection is blue and orange. | all | `theme/mod.rs`, `dock/render.rs`, `status_bar.rs`, `asset_browser/tile.rs`, `conductor/sidebar.rs` |
| 5 | Muted text fails 4.5:1: `#888` is about 2.9:1 on the status bar and 4.0:1 on panels. Object count, FPS, asset count, entity id and disabled labels are hard to read. | 1-empty, 7-playing | `theme/mod.rs`, `status_bar.rs` |
| 6 | Dock tabs run together (6 px insets), the active tab is lighter than the content it owns, and strips, bodies and toolbar are three unrelated greys. | 1-empty, 6-console | `dock/render.rs` |
| 7 | The viewport's grid label is cut in half by the toolbar, and the grid hatches over every sprite as strongly as over the empty scene. | 1-empty, 2-entity | `panel_renderer/mod.rs`, `theme/mod.rs` (`grid_*`) |
| 8 | Hierarchy rows are bare text with no type; a leaf's name starts left of a parent's, so siblings do not align. | all | `hierarchy/mod.rs`, `icons.rs` |
| 9 | The toolbar shouts: one active tool and three view toggles share one saturated blue, brighter than the scene, and stray separator lines stand beside already-boxed groups. | 1-empty, 7-playing | `toolbar.rs`, `view_toggles.rs`, `toolbar_strip.rs` |
| 10 | Asset tiles are the brightest chrome on screen; the count floats on a row of its own; the `sheet` badge covers the art. | 4-assets | `asset_browser/tile.rs`, `header.rs` |
| 11 | The F8 chat is a different program: 22 px title, its own type sizes, a full-height cyan edge, a cyan grip and a cyan-boxed button, every hint as loud as the answer. | 8-chat | `engine_core/src/game/harness/panel.rs`, `directory.rs`, `composer.rs` |
| 12 | Empty states say nothing useful: "No selection", a blank Console, "No song open" twice. | 1-empty, 5-conductor, 6-console | `panel_renderer/inspector.rs`, `console.rs`, `conductor/` |

Overlap with open issues: #137 asks for type icons (defect 8 does that item; search, reorder, eye and
lock, menu and root row stay there). #99 lists the menu bar's guessed widths (defect 3) and the status
bar's sections and raw FPS (defect 5). #138 and #259 add behaviour, not looks; neither is touched.

## Direction

**A calm dark tool. The scene is the brightest thing on screen.** Chrome is dark, cool grey and flat;
boxes appear only where something is pressed, typed into or floating.

- **Type** (DejaVu Sans, already shipped): 12 small (hints, status, badges, tile names), 13 body
  (rows, labels, menus, fields; digits in the mono face), 15 heading (entity name, dialog titles; bold).
  Nothing under 12.
- **Spacing**: the 4-point tokens in `layout.rs`. 4 between a control's parts (`GAP`), 8 inside panels
  (`PADDING`), 24 menu and inspector rows, 28 headers. Text is centred in its row's rect, never placed
  at a guessed baseline.
- **Surfaces**: the frame (menu bar, tab strips, status bar) is a new `chrome` tone, darker than
  panels; panel bodies are `surface_1`; section heads, toolbar groups, tiles and menus are `surface_2`;
  fields are wells darker than the panel with a quiet border; buttons `surface_3`. The 1.35:1 ladder
  test stays as it is.
- **Fields at any width**: the label column gives way first (at most 40% of the row), then the inputs
  shrink; the inspector's minimum rises from 200 to 280 points, its default, the narrowest at which a pair of
  `-100.00` values is whole. A value too
  long for its box ends in an ellipsis and its tooltip carries the whole of it. While it is being
  edited the text scrolls sideways to keep the caret in view, and clicks and the selection follow.
- **Accent**: cyan marks focus, selection (rows, tiles, the active tool, the viewport outline) and a
  primary action, and nothing else. As a fill it is a dark cyan that white text reads on. Sensor
  colliders move from cyan to violet so they are not mistaken for a selection. Green and red stay for
  Play and Stop, red and green for X and Y, amber for errors.
- **Icons**: the existing stroke set, one weight, `text_secondary` at rest and `text_primary` when hot.
  Hierarchy rows gain one per type: sprite, body, camera, UI, sound, backdrop, script, plain entity.
- **States**: *button* — surface_3, lighter on hover, darker pressed, flat and muted disabled.
  *Tab* — active takes the panel body's tone and primary text and joins its content; inactive is chrome
  with secondary text. *Row* — transparent, faint fill on hover, dark cyan fill plus a cyan bar for the
  primary selection; other selected rows wear the fill at half strength and no bar, as today. *Toggle that is on* — a neutral raised fill; only the active tool is cyan.
  *Focus* — the 2 px cyan ring, everywhere, unchanged.
- **Contrast**: text 4.5:1 on every surface it is drawn on, disabled text included; icons and focus
  rings 3:1. Tests in `theme/tests.rs` hold every pair.
- **Chat**: reads the same `ui::Theme` the editor derives, so header, type, button, hints and field
  match; cyan is left on its focused field only.

Not in this pass: scripting, scene format, gameplay, new dependencies, removed features. The web
playground shares these crates and gets the look at its next build; only building and shipping that
bundle is out. `scripts/check_wasm.sh` and a capture at the narrow overlay width cover it here.

## Results

Tracking issue: beinsiculous/insiculous_2d#323. After captures: `screenshots/after-{100,150}/`, the same eight
states, and `after-extra/` (keyboard traversal, a tooltip, two selected, the inspector at its minimum, a 640 px window).

| # | after | seen in |
|---|---|---|
| 1 | Labels, badges, headings and [X] share their row's centre line. | 2-entity |
| 2 | Every value ends inside its box; the texture slot shows the file name; the caret stays in view while editing. | 2-entity, 9, 12 |
| 3 | Flat left-aligned rows, a mark column, right-aligned shortcuts, a drawn submenu arrow, measured bar titles. | 3-menu |
| 4 | Cyan is left on the active tool, the selection, the focus ring and the chat's field. | all |
| 5 | Every text token is at least 4.5:1 where it is drawn, held by a theme test. | 1-empty, 7-playing |
| 6 | Tabs have 8 px insets and a rule; the active one takes its content's tone; strips share the chrome tone. | 6-console |
| 7 | The grid label is a chip at the bottom left; the grid is softer and the axes still read. | 1-empty |
| 8 | A type icon a row, with an arrow column reserved so siblings align. | all |
| 9 | One cyan tool; view toggles are neutral raised buttons. | 1-empty |
| 10 | Neutral tiles, the count in the header, the badge in a strip of its own. | 4-assets |
| 11 | The chat takes the editor's type, tones, button and field. | 8-chat |
| 12 | Inspector and Console say what to do next; the Conductor says once that no song is open and how to open one. | 1-empty, 5, 6 |

Two lessons from review. A layout test on placeholder metrics passed while the shipped font still cut `1.00` to `1.…`:
a test about text fitting loads the shipped face. Text wrapped at one size must be drawn at that size.

An asset slot shows its file's name when the path does not fit, the path in its tooltip; a long name under an asset tile takes a second
line. Text is cut only past that, its tooltip whole.

The chat stops above the status bar, which stays whole under it. It still covers the panels behind it, as a menu does. The asset count,
which its edge used to cut to "1 as", draws whole or not at all. The demo's
HUD is laid out inside the scene view, so the hierarchy no longer hides it while Playing.

Existing tests: no test was removed. These expectations changed, each because the design did:

| test | was | is | why |
|---|---|---|---|
| label column on a 150-point row | the full 100-point label width | 40% of the row | labels had crowded values out of a narrow panel; a new assertion holds that the control gains the room |
| colour block height | 42 | 50 | its two rows grew from 16 to 20 points; the "content fits inside" assertion is untouched |
| ring differs from the focused border | `accent_blue` | `accent_fill` | the token was renamed; the assertion is the same |
| the engine's own button after a game's HUD | 14 | the theme's body size | buttons now take the editor theme's type; the HUD's 14 is still asserted |
| long status message is cut | window 1280 wide | 900 wide | the message now has more room and fits at 1280, so the narrower window keeps the case tested |
