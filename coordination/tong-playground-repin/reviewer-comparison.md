# Reviewer comparison — Tong playground re-pin

Wall time is measured from dispatch to completed review output. Findings count numbered findings;
real/false/policy are adjudicated dispositions after checking the code.

| round | reviewer | findings | real | false | policy rebut | wall time | notable catch |
|---|---|---:|---:|---:|---:|---:|---|
| plan 1 | Claude | 8 | 8 | 0 | 0 | 242 s | “The migrated project is the Pong snapshot laid over Tong's bundle” — sparse store tests could not see the VFS hybrid. |
| plan 1 | Gemini | 10 | 8 | 0 | 2 partial | 332 s | “Concurrent migrations can overwrite newly saved Tong work” — destination absence had to be checked in the write transaction. |
| plan 1 | Codex | 5 | 4 | 0 | 1 partial | 97 s | “A complete stored snapshot still inherits unrelated Tong bundle files” — independent confirmation of the VFS bleed. |
| plan 2 | Claude | 9 | 8 | 0 | 1 partial | 323 s | “A returning visitor with saves can never have their old project and Tong together” — led to the separate Pong Classic product decision. |
| plan 2 | Gemini | 10 | 9 | 0 | 1 partial | 322 s | “Recovery export → canonicalized import either traps users in a permanent recovery loop or silently hides unrecovered edits” — recovery needed provenance, then became direct copy. |
| plan 2 | Codex | 4 | 4 | 0 | 0 | 143 s | “Export-only reconciliation excludes projects larger than the archive limit” — direct recover-as-copy removed the archive ceiling. |
| code batch 1 production | Codex | 0 | 0 | 0 | 0 | 70 s | No actionable findings; shape-only writes, ordering and phase timing matched the implementation. |
| code batch 1 tests | Codex | 0 | 0 | 0 | 0 | 53 s | No actionable findings; static review supplemented by the planner's full green gates. |
| code batch 1 | Planner | 0 | 0 | 0 | 0 | during gates | Read every production hunk and all new tests; no findings or fix hunks. |
| code batch 2 | Claude | 10 | 9 | 0 | 1 | 286 s | “`boot_migration` can redirect to the slug already requested” — an unreadable source or Classic becomes an infinite reload. |
| code batch 2 | Planner | 8 | 8 | 0 | 0 | during gates | Recovery rejects the fresh-Tong and recovery-copy states its picker metadata exposes; imported entry scenes can escape the project root. |
| code batch 2 fixes | Claude | 7 | 3 | 0 | 4 | 397 s | “Classic and recovery copies open the bundle's scene” — the baseline pin changed old-URL behavior. |
| code batch 2 fixes | Planner | 1 | 1 | 0 | 0 | during gates | Production comment named a future batch; no behavioral finding. |
| code batch 2 review fixes | Claude | 3 | 3 | 0 | 0 | 152 s | “`copied_entry_scene` is not the old URL's boot rule” — direct children and extension casing differed. |
| code batch 2 review fixes | Planner | 0 | 0 | 0 | 0 | during gates | Focused CAS, alias and entry-scene delta clean. |
| code batch 2 closeout | Claude | 4 | 4 | 0 | 0 | 125 s | Import scene parsing needed the same direct-child rule without parsing sidecars. |
| code batch 2 closeout | Planner | 0 | 0 | 0 | 0 | during gates | Nine-file closeout matched the accepted scope. |
| code batch 2 narrowed | Claude | 3 | 3 | 0 | 0 | 134 s | “a nested entry scene now bypasses import scene validation” — resolved by reverting the broad schema. |
| code batch 2 narrowed | Planner | 0 | 0 | 0 | 0 | during gates | Narrow design preserved fallback behavior. |
| code batch 2 settlement | Claude | 4 | 1 | 0 | 3 | 165 s | “the new guard asserts a value it supplies itself” — fallback test moved to the real copied VFS. |
| code batch 2 settlement | Planner | 0 | 0 | 0 | 0 | during gates | No production finding; test-only correction gated. |
| code batch 3 | Claude | 2 | 2 | 0 | 0 | 77 s | “A second human player cannot control only their own tong” — led to explicit editable seat merging. |
| code batch 3 | Codex | 2 | 1 | 0 | 1 | 94 s | “A serve can start after the winning point” — the winning-score guard closed the phase gap. |
| code batch 3 | Planner | 0 | 0 | 0 | 0 | during gates | Read every non-test hunk and all new tests; no findings. |
| code batch 3 fixes | Claude | 3 | 2 | 0 | 1 | 35 s | “Both jaw-isolation tests pass even when input leaks between seats” — reversed the test inputs so a leak closes the other jaw. |
| code batch 3 fixes | Codex | 0 | 0 | 0 | 0 | 36 s | No actionable findings; seat isolation and the serve guard were judged sound. |
| code batch 3 fixes | Planner | 0 | 0 | 0 | 0 | during gates | Eight-file accepted-fix delta clean. |
| code batch 3 final | Claude | 2 | 2 | 0 | 0 | 49 s | “Space is pressed to serve at 7 and never released” — the edited-threshold refusal test needed a real second activation. |
| code batch 3 final | Codex | 2 | 2 | 0 | 0 | 58 s | “Editing the threshold can launch a rally after the winning score” — winner declaration now resets the Ball after live edits. |
| code batch 3 final | Planner | 1 | 1 | 0 | 0 | during gates | Corrected one reversed court-direction comment. |
| code batch 3 settlement | Claude | 2 | 2 | 0 | 0 | 45 s | “the live-edit test never proves there was a launch to cancel” — added the two final velocity assertions. |
| code batch 3 settlement | Codex | 0 | 0 | 0 | 0 | 44 s | No actionable findings; reset commands suppress same-phase velocity writes. |
| code batch 3 settlement | Planner | 0 | 0 | 0 | 0 | during gates | Four-file settlement delta clean; two accepted assertions added after review. |
| code batch 4 engine | Claude | 1 | 1 | 0 | 0 | — | “the new v9 recovery sentence promises more than recovery can do” — narrowed `WEB_MIGRATIONS.md` to the `pong` source only. |
| code batch 4 engine | Codex | 0 | 0 | 0 | 0 | — | No actionable findings; version constants and preview paths verified. |
| code batch 4 engine+web | Planner (Kimi) | 0 | 0 | 0 | 0 | during gates | Staged engine/web trees and 9/9 initial browser scenarios verified. |
| code batch 4 web (review-14) | Claude | 7 | 6 | 0 | 1 | — | “Recover as a copy discards unsaved edits without asking” — added dirty confirm, `deploy.yml` gate, early-enable controls and live region. |
| code batch 4 web (review-14) | Codex | 3 | 3 | 0 | 0 | — | “Fresh Tong incorrectly advertises migration of saved Pong” — restricted migrate suffix to `migration.target`. |
| code batch 4 web fixes | Planner (Kimi) | 1 | 1 | 0 | 0 | during gates | “`ready()` no longer upholds its picker-settled contract” — split `editorReady()` vs `ready()`. |
| code batch 4 web (review-15) | Claude | 8 | 5 | 3 | 0 | 40 s | “a picker scan that finishes mid-transition re-enables the controls the transition just disabled” — serialized with `activeTransitions`. |
| code batch 4 web (review-15) | Codex | 2 | 2 | 0 | 0 | 100 s | “Recovery freezes the detached placeholder canvas, allowing unconfirmed edits to be lost” — switched to container `inert` on `.stage` and `#dock`. |
| code batch 4 web (review-16) | Claude | 5 | 4 | 0 | 1 | 63 s | “'Delete project' reloads the slug it just deleted” — stored-only Delete now navigates directly to a surviving bundled slug. |
| code batch 4 web (review-16) | Codex | 2 | 2 | 0 | 0 | 142 s | “The post-recovery 'stay here' branch does not restore saving” — removed broken stay branch since `drain_then_epoch` already drained. |
| code batch 4 web (review-17) | Claude | 4 | 2 | 0 | 2 | 80 s | “The Project select names a Rust game until the scan finishes” — added neutral `"Reading projects…"` placeholder option. |
| code batch 4 web (review-17) | Codex | 2 | 2 | 0 | 0 | 151 s | “Recovery can discard queued edits without confirmation” — wired `commandBarrier()` before dirty check and confirm. |
| code batch 4 web (review-18) | Claude | 5 | 2 | 1 | 2 | 82 s | “Recovery leaves Play ↗ live and ignores an open preview” — disabled `#play-button` and added `previewOpen()` refusal. |
| code batch 4 web (review-18) | Codex | 1 | 1 | 0 | 0 | 131 s | “A stalled archive-destination read permanently disables Export” — added 10 s `ARCHIVE_SLUG_DEADLINE_MS` timeout. |

The two partial timing/manifest rebuttals are recorded verbatim in the approved plan. No reviewer
finding was silently dropped; the user chose full recovery and then separate Pong Classic.

Batch 1 availability record: Kimi timed out on the full and split diffs without verdicts; DeepSeek
rejected its configured `deepseek-flash` model; Claude reported its five-hour credit limit. These
were no-review attempts. Codex completed both independent halves, so no finding was skipped and no
review waiver was used.
