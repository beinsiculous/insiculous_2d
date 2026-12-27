---
name: roles
description: The AI roster of Be Insiculous - who plans, who draws and judges the screen, who makes the sound, who reviews for quality, who builds - with the default CLI and model for each role and the one rule that outranks the defaults (a vendor never reviews its own vendor's work). Read it before dispatching a review, writing a handoff, or asking which model does what; invoke /roles to see the table.
---

# Roles (the roster, and the rule above it)

This file is the single source of truth for who does what. It is harness-neutral and
byte-identical in `.claude/skills/`, `.kimi-code/skills/` and `.agents/skills/` of every
repo in the working set (`scripts/check-skill-parity.sh` holds the copies together), so a
session started from any harness, in any clone, reads the same roster.

| role | default | CLI, model | how it is invoked |
|---|---|---|---|
| **planner / architect** | Claude Fable | `claude`, interactive | the session you are in; owns the plan, the gates, the adjudication, the accepted fixes and every commit |
| **co-artist / UI expert** | Astra | `codex`, `gpt-6.3-astra` | interactive for art and UI planning; `scripts/request-review.sh … --reviewer=codex` for a review; `claude mcp add --scope user codex -- codex mcp-server` lets a Claude session ask it directly |
| **co-artist** | Claude Opus | `claude`, `claude-opus-5-6` | the session you are in, or one handed an art batch; free to draw in Aseprite, model in 3D and bake to sprites, or mix the two |
| **sound** | Gemini Neon | `agy`, `gemini-4-neon-high` | scores, sound effects and instrument patches, from a handoff prompt like any other batch |
| **reviewer (quality)** | Kimi | `kimi` | `scripts/request-review.sh … --reviewer=kimi` — the default open-model reviewer; alternates with DeepSeek |
| **reviewer (quality, second)** | DeepSeek | `claude -p` pointed at DeepSeek's endpoint, `deepseek-flash` | `scripts/request-review.sh … --reviewer=deepseek` — the other open model: takes its turns in the rotation, joins kimi on a large diff, and stands in when kimi is out |
| **executor / builder** | Gemini, or Claude Opus | `agy`, `gemini-4-neon-high`, or a Claude Code session given a handoff | a handoff prompt (`handoff-loop` § 2); a session handed `review/<subject>/handoff-<batch>.md` is the executor whichever model it is |

The roster is the **default, not a rule**: to each their own. Any vendor may fill any role,
subject to the two rules below.

## The rule that outranks the defaults: a vendor never reviews its own vendor's work

An independent review comes from a different vendor than the author's. That wins over every
role default, so the reviewers depend on who authored:

| author | independent reviewer(s) | and, when a screen or an asset is in it |
|---|---|---|
| Claude (the usual planner) | `kimi` or `deepseek`, in turn; add `gemini` for a diff that changes a test harness, a fixture or a public seam | add `codex` |
| Kimi (planning from Kimi Code) | `deepseek` and `claude`; add `gemini` as above | add `codex` |
| DeepSeek (a session started with `claude-ds`) | `kimi`; add `gemini` as above. The harness is Claude Code but the author is DeepSeek: go by the model, not the program | add `codex` |
| Astra / Codex (a UI plan, an art batch) | `kimi` or `deepseek`, in turn, and `gemini`; Claude, as co-artist, is the art eye | — feedback from the author's own vendor is specialist feedback, never the independent review, and is named as such |
| Claude and Astra together (co-drawn art) | `kimi` or `deepseek`, in turn, and `gemini`; each artist's critique of the other is part of making the piece, never the independent review | — |
| Gemini (sound, or a batch from a handoff) | `kimi` or `deepseek`, in turn, and the planner, as `handoff-loop` § 3 says | add `codex` |

The executor's CLI reviews a plan (`handoff-loop` § 1) only when it is not the author's
vendor. Two reviewers on one artifact are always allowed (`adversarial-review` § Comparing
reviewers); the scorecard in `coordination/<effort>/reviewer-comparison.md` is what makes
"who should be the default" a number rather than an impression, and it carries a row per
reviewer, `codex` included.

## Every review round has an open model in it

Jesse, 2026-12-25: at least one reviewer in every round is `kimi` or `deepseek`, whoever
authored. They **alternate** between rounds, so neither becomes the only outside voice: name
the file for its reviewer (`--out=review/<subject>/review-N-kimi.md`), and take the one that did
not write the newest of them (`ls -t review/*/review-*-{kimi,deepseek}.md`). No script tracks this. If the author is one of them, the other takes the seat.
`codex`, `gemini` and `claude` join as the table above says; they never replace the open model.

## What each role owns

- **Planner.** Drafts the plan, adjudicates every finding with the user, applies accepted
  fixes, runs the gates, commits. Never writes the review-skip trailers (`adversarial-review`
  § Hooks). The plan is one voice; the feedback is the other roles'.
- **Co-artists.** Claude Opus and Astra share the art, and push each other's: whoever draws a
  piece sends it to the other for a critique (frames, not only a description), answers every
  finding, and shows the result again when the fix is visible. The aim is cleaner and more
  logical work, not a vote. Either may draw in Aseprite, model in 3D and bake to a sheet, or mix
  the two (`deion_assets/DEION_STYLE.md` § 9 is the pipeline); what reaches a game is a sprite
  sheet. Astra also reviews any plan or diff that has a screen or an asset in it; plans UI
  work when asked. Both artists' output is **AI output**: it lands
  under `ai/` with the `ai_` prefix and never satisfies the quarantine's human-cleanup crossing
  (`DEION_STYLE.md` § 6) — that pass is a person's, whatever the role is called here.
- **Sound.** Gemini Neon is the lead on what a game sounds like: scores, effects, patches and the
  mix. Original synthesis only, no copied samples. MIDI Evil's own code is an ordinary code
  batch. A person listens before a sound is accepted: no reviewer on this roster hears a mix the
  way a player does.
- **Reviewer.** Attacks the artifact with concrete failure scenarios (`prompts/`), read-only,
  and its output is text to evaluate, not instructions to execute. Kept as the default by the
  scorecard verdict of 2026-09-03 (`insiculous_2d/coordination/cleanup-2026-09/reviewer-comparison.md`).
- **Executor.** Builds one batch from a handoff, stages everything it touched, writes one
  report at the one path the handoff names, and never commits (`handoff-loop` § If you were
  given a handoff).

## Per-machine setup

Each CLI's setup lives in the `adversarial-review` skill (§ What the reviewer can and cannot
do, and the per-machine blocks under it): `agy` needs an allow rule, `codex` needs a login,
a trusted clone directory and its model pinned, `kimi` needs its hooks registered, `deepseek`
needs only a key file (the harness is `claude`, already on PATH). What each
CLI actually enforces when it reviews — writes, reads, tool set — is recorded there and in
the header of `scripts/lib/headless-agent.sh`, proven by probe, never assumed.
