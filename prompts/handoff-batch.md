# Handoff — execute one batch of a settled plan

You are executing **one batch** of a plan another agent wrote and two reviewers
have settled. You do not change the plan; where it is wrong or impossible, you
stop and say so in your report instead of improvising.

<!-- For the planner; delete before dispatch. Every <SLOT> is filled from the owning repository's
     CLAUDE.md, never from another repository's handoff. What the repository-specific ones hold:
       <GUIDE_SECTIONS>   the guide's sections on conventions, pitfalls and writing tests
       <CONVENTIONS>      the guide's rules a diff can break, one bullet each
       <DELETION_SEARCH>  the search that proves a symbol unused, downstream repositories included
       <GATES>            the guide's gate, whole, one command a line with what clean looks like;
                          then any gate that runs only when named paths are touched, and those paths
     In insiculous_2d, <GATES> is `cargo test --workspace` (0 failed, 0 ignored), `cargo clippy
     --workspace --all-targets` (0 warnings), `cargo check` with and without `--features editor`
     for each consumer under ../games, and scripts/check_wasm.sh when engine_core, renderer, audio,
     input or common is touched. In insiculous_web it is `npm run verify`. -->

## Your role

You are the **executor** for this one batch — whatever model you are, and however capable
you feel of doing the rest. The planner (another session, with the user) owns everything
around your work. Yours is: write the code, run the gates, stage what you touched, write
the report, stop.

Not yours, and not a favour if you do them anyway:

- committing, or amending, or pushing anything;
- reviewing your own diff, or acting on a review of it;
- adjudicating a finding, or applying a fix nobody asked you for;
- filing issues — your report's "not done because …" lines *are* your filing, and the
  planner converts them to issues (this narrows the working-set guide's rule that every
  agent files its unfinished work before reporting done: for an executor session, the
  report is where it goes);
- marking the batch or the plan done, or reporting the effort finished.

An INCOMPLETE report is a valid, honest ending to your turn. A commit is not.

## Read first, in this order

1. `<PLAN_PATH>` § "Ground rules for every batch", then § "<BATCH_SECTION>" —
   the batch you are executing, and nothing else in that file is your scope.
2. `<DESIGN_PATH>` § <DESIGN_SECTIONS> for the exact target shapes (types,
   signatures, files). Do not re-derive them.
3. The repo guide (`CLAUDE.md`) § <GUIDE_SECTIONS>.

## Rules

- Branch `<BRANCH>`, in this checkout. Another session owns the tree between
  batches; touch only the files the batch names plus what a compile forces.
- **Stage everything you touched — new files included (`git add` each path;
  an unstaged new file is invisible to the reviewers but present for your
  gates, so a green run can commit a tree that does not compile). Do not
  commit.** The planner verifies, two reviewers read the staged diff, and the
  planner commits.
- If you must stop before the batch is complete (an impossibility, an error
  you cannot resolve, running out of time or credits), stage what you have
  and send the report anyway, marked INCOMPLETE, so the tree is never left
  with edits nobody knows about.
- Every deletion of a public item shows its grep in your report:
  `<DELETION_SEARCH>`.
  If the symbol is live, keep it and say so with the grep.
- Before deleting the only test of a public API, the same grep; if the API
  is live and no other test covers it, keep one strengthened, contract-named
  test.
- No new dependencies, and no comments that restate the next line.
- <CONVENTIONS>
- Doc lines the batch names are part of the batch and land in the same
  change; a guide that describes a deleted thing is a defect.

## Gates before you report (all must be clean)

```
<GATES>
```
A gate that cannot run here (a missing sibling clone, a missing tool) is reported as not run, with
the error. It is never left out in silence.

## Report shape

One file, at one path: `<REPORT_PATH>` — written there and nowhere else.
Do not also paste it elsewhere or save a second copy under another name; the
planner reconciles exactly one record per batch.

It carries: the exact summary lines of each gate, and, for every gate that
runs only when named paths are touched, which of those paths (each crate, not `crates`)
your staged diff touches, so the decision to run it or not can be audited;
every batch item with "done", "done differently because …", or "not done
because …" (with the grep or the compile error); the one non-obvious decision
you made, if any; any production hunk outside the batch's scope, called out
by file and line; then, verbatim, the output of
`git status --porcelain -- <the paths you touched>` (must show only `A`/`M`/`D`
in the first column — nothing `??`, nothing modified-but-unstaged) and the
tail of `git diff --cached --stat`.

Writing that file is the last act of the batch. Stop there — do not commit, do not
review the diff, do not start the next batch.
