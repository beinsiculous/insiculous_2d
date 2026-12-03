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

The two partial timing/manifest rebuttals are recorded verbatim in the approved plan. No reviewer
finding was silently dropped; the user chose full recovery and then separate Pong Classic.

Batch 1 availability record: Kimi timed out on the full and split diffs without verdicts; DeepSeek
rejected its configured `deepseek-flash` model; Claude reported its five-hour credit limit. These
were no-review attempts. Codex completed both independent halves, so no finding was skipped and no
review waiver was used.
