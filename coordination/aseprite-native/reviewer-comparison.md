# Aseprite Native — reviewer scorecard

One row per review. `real` = findings accepted; `false` = rebutted on inspection of the tree;
`policy` = conflicted with a standing ruling (the issues, a decision of record, Jesse's kickoff
rulings); `notable` quotes the catch worth remembering, because the review files are transient;
`time` is wall clock from the dispatch timestamp to the review file's mtime. External Tools'
scorecard (`../external-tools/reviewer-comparison.md`) is the baseline this effort reads.

| subject | reviewer | findings | real | false | policy | notable | time |
|---|---|---|---|---|---|---|---|
| plan v1 (round 1) | kimi | 9 | 9 | 0 | 0 | decoded memory unbounded by length checks (a 1 MiB file declaring 65,535 frames); a group's opacity and a per-frame palette outside the composite; a plain `Sprite` shows the whole sheet (`Sprite::new` is the full texture); a game-held `SpriteSheet` is never updated; a resized PNG keeps a stale grid; two pipelines, one eviction; a shrunk or removed active clip freezes the sprite (`sprite_system.rs:44`); a failed thumbnail never retried; a zero duration is infinite fps | 3 m 40 s |
| plan v1 (round 1) | gemini | 9 | 8 | 1 | 0 | real: named palette entries desync the parser; the exporter's sheet is `min(frames, 4)` columns and transparent RGB is retained under alpha 0; negative `i16` cel offsets; the cel-length rule rejects compressed cels; linked-cel chains and missing targets; a half-written save; the plain `Sprite`; zero duration; false: a dropped texture resource crashes a cached bind group (`remove_texture` drops a map entry, nothing calls `destroy`, wgpu refcounts the view) | 4 m 58 s |
| plan v1 (round 1) | codex | 6 | 6 | 0 | 0 | two new angles: the chunk-count fallback was reversed (new unless zero, then old); a resized atlas leaves a plain sprite's cell region stale, so a region equal to one old cell is re-mapped; plus the z-index and the opaque background layer on the composite finding; the rest = kimi's and gemini's; dispatched after kimi exited | 1 m 49 s |
| plan v2 (round 2) | kimi | 8 | 8 | 0 | 0 | the encoded file is read whole before any limit (`vfs::file_size` exists); `Renderer::replace_texture` has no owner holding both the textures and the pipelines (`render_manager.rs:32-39`, `assets.rs:132`); a playground re-import never reaches loaded textures; a removed clip during a resize leaves an invalid region; indexed cel opacity bypasses the layer refusal; the scene wire cannot tell an omitted region from an authored full one (`scene_data.rs:174-179`); the upload pipeline's destination and validation; cels bounded by the canvas reject cropped art | 5 m 51 s |
| plan v2 (round 2) | gemini | 9 | 7 | 1 | 0 | real: a tag rename serializes the clip away (keep the name, stop); a scene load through `SetComponentCommand` dirties the scene and cannot run in a game build; a removed cell index; the prepared-sheet cache stale after a reload; palette `0x2019` applied from index zero; `fps` float equality in the parity check; off-canvas cels; in part: a tall sheet past the GPU limit (already refused before allocation; the exporter's PNG fails the same way); false: a half-written save whose stamp never advances (`ChangeStamp` carries the byte length) | 4 m 47 s |
| plan v2 (round 2) | codex | 4 | 4 | 0 | 0 | one new angle: a present-but-invalid sidecar lets a sheet's PNG go pixels-only (remember what was loaded as a sheet; keep both until the pair validates); the displayed region of a paused animation after a resize; the cache's ownership and the removed cell = kimi's and gemini's; dispatched after kimi exited | 0 m 58 s |
| batch 2, full diff | deepseek | 5 | 2 | 0 | 3 | “The PNG now renders only its top-left quarter” when an image replaces a master. Fixed alongside repeated warnings. Jesse kept replacement and grid reconciliation in Batch 3. The metadata cache retains composed pixels through a scene load. | 6 m 01 s |
| batch 2, engine core | kimi | 4 | 4 | 0 | 0 | “Calling `unload_texture(H1)` again returns `false`, but `handle_to_path` still maps H1 to the master,” allowing a stale unload to drop the replacement handle's metadata. Also found the stopped-animation region, lost error kind and duplicate warnings. | 7 m 10 s |
| batch 2, editor and playground | kimi | 2 | 2 | 0 | 0 | “An explicitly supported import succeeds and runs, but the resulting project fails the repository’s layout validation” when the uploaded extension is uppercase. Imports now use lowercase extensions. The other finding confirmed the master-to-PNG crop bug. | 13 m 09 s |
| batch 2, fixes to loading and assignment | kimi | 0 | 0 | 0 | 0 | “No findings.” | 4 m 14 s |
| batch 2, upload naming | kimi | 1 | 1 | 0 | 0 | “Re-importing `hero.ASE` with `replace=true` now targets and overwrites `hero.ase`” when an archive already contains both. The exact existing name now takes precedence when replacing a master. | 2 m 06 s |
| batch 2, upload compatibility follow-up | kimi | 0 | 0 | 0 | 0 | “An existing exact mixed-case path is selected consistently during both the replacement prompt and the confirmed write.” | 1 m 52 s |
| batch 3, full diff | kimi | 3 | 3 | 0 | 0 | A sheet reload erased an authored crop with no selected clip, Stop replayed obsolete clip names over paused edits, and static PNG sprites kept the prior sampler. | 9 m 06 s |
| batch 3, renderer and scene | deepseek | 7 | 3 | 1 | 3 | Retaining a removed tag exposed a nonexistent frame to scripts. A first sidecar needed to apply its sampler, and asset lookups could mask pending disk changes. | 13 m 55 s |
| batch 3, crop and playback fixes | kimi | 1 | 1 | 0 | 0 | Retaining a live PNG sheet's metadata also suppressed scene-load validation and hid malformed sidecars from explicit loads. | 8 m 07 s |
| batch 3, clip query and sampler fixes | kimi | 0 | 0 | 0 | 0 | The unresolved clip and first-sidecar sampler cases passed review. | 2 m 08 s |
| batch 3, sheet revalidation | kimi | 2 | 2 | 0 | 0 | Speculative scene loads could refresh a live sheet, and a PNG could gain its first sidecar while its old pixels remained in the cache. | 4 m 46 s |
| batch 3, scene preflight | kimi | 1 | 1 | 0 | 0 | A texture failure in the committed pass could occur after the live world was cleared. The replacement now installs only after it builds successfully. | 5 m 50 s |
| batch 3, atomic scene replacement | kimi | 2 | 2 | 0 | 0 | A sidecar saved between passes could lose its change stamp, and browser preflight could upload an unchanged sheet twice. | 4 m 42 s |
| batch 3, final sidecar adoption | kimi | 0 | 0 | 0 | 0 | “Verdict: Mergeable.” The browser also confirmed one sheet upload on cold open. | 4 m 10 s |
| batch 4, engine | kimi | 0 | 0 | 0 | 0 | “Mergeable.” | 2 m 27 s |
| batch 4, Pong text | kimi | 0 | 0 | 0 | 0 | “Mergeable based on static review.” The binary assets were checked locally against the pinned art commit. | 1 m 35 s |
| batch 4, Deion sync | kimi | 3 | 3 | 0 | 0 | Retiring the old pair can leave a game still naming its PNG. Update consumer paths in the same change. The capsule destination stays PNG-only and concept masters remain reference-only. | 6 m 06 s |
| batch 4, Deion sync | gemini | 3 | 2 | 1 | 0 | Masters can ship “hidden quarantined AI layers.” Paid builds use flattened pairs. A free master must have its verified export pair at the pin. The existing AI filename check already covers every extension. | 8 m 18 s |
| batch 4, Deion rollout follow-up | kimi | 0 | 0 | 0 | 0 | “Resolved paths prevent relative-path bypass of the capsule guard.” | 2 m 09 s |
| batch 4, Deion rollout follow-up | gemini | 2 | 0 | 2 | 0 | Confirmed that the capsule check receives a resolved list path and that no Python caller uses the renamed internal helper. | 0 m 50 s |
| batch 4, Deion paid gate follow-up | kimi | 2 | 2 | 0 | 0 | “Symlinked Aseprite masters bypass the new paid-release gate.” The release README also needed the updated contract. | 2 m 35 s |
| batch 4, Deion paid symlinks | kimi | 1 | 1 | 0 | 0 | “Clean-named symlinks still bypass both paid-release checks.” The gate now checks visible names and resolved targets. | 2 m 03 s |
| batch 4, Deion paid link targets | kimi | 2 | 2 | 0 | 0 | “A trailing slash lets the root asset-directory symlink bypass target inspection.” The gate resolves the root independently and accepts directories with master-like suffixes. | 2 m 45 s |
| batch 4, Deion paid asset root | kimi | 1 | 1 | 0 | 0 | “Resolved `ai_*` directories now bypass the paid-release gate.” Restored quarantine for the prefix on directories and tested it alongside a permitted `exports.ASE` directory. | 1 m 41 s |

## Sprint totals

| reviewer | reviews | findings | real | false | policy | partial |
|---|---:|---:|---:|---:|---:|---:|
| kimi | 22 | 42 | 42 | 0 | 0 | 0 |
| gemini | 4 | 23 | 17 | 5 | 0 | 1 |
| deepseek | 2 | 12 | 5 | 1 | 6 | 0 |
| codex | 2 | 10 | 10 | 0 | 0 | 0 |
| Total | 30 | 87 | 74 | 6 | 6 | 1 |
