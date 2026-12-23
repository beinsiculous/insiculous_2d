# Native Harness chat

From the engine checkout, run either command with Python 3 and a signed-in
Codex CLI on PATH. On Windows the launcher expects `python`, elsewhere `python3`.

```sh
cargo run --features editor,harness --bin editor -- examples
cargo run --features harness --example hello_world
```

Press **F8** to open chat and **Enter** to send. Arrow keys, Home, End,
Backspace and Delete edit the prompt. Scroll with the wheel, a trackpad,
or Page Up and Page Down. Long transcripts show the visible line range. Press F9 then F6
to reset the conversation or Escape to close. Closing preserves the draft
and lets a pending request finish. After an error, edit the draft or press
Enter to retry. Plain chat attaches no snapshot, screen or audio.

During a request, press **Ctrl+.** (**Command+.** on macOS) to cancel
without closing chat. The draft and any open preview stay available for retry.
Cancellation stops local work and cannot recall data already sent. Claude shows
text as it arrives. Codex shows each completed assistant message, which may
mean a single update at the end. Only the final successful answer enters
history, recall and handoff. A cancelled or failed preview of a reply disappears.

With an empty prompt, press **Up** to browse this assistant’s last four
answered questions, newest first. **Down** moves forward and returns to a
blank prompt after the newest question. Editing stops browsing so the arrows
cannot overwrite your draft. Only the text returns. Check any current preview
before pressing Enter. F9 then F6 clears recall along with the conversation.

## Read one answer

With chat idle and no attachment, press **Ctrl+Page Up** to read the latest
completed reply from the top. Press again for older replies. **Ctrl+Page Down**
moves forward and returns to the full transcript after the newest reply.
Use **Page Up** and **Page Down** or the wheel to scroll. On macOS use Command.

In this view **F2** copies the full reply until you select a code block. It includes original code
fences, indentation and line breaks. Visual wraps, the question and the reply
number stay out of the clipboard. The draft remains editable. Sending, closing,
opening sessions or attaching context leaves this view. F5 uses the selected exchange for handoff.

Remove attachments before searching chat history or reading individual replies.
Use **Ctrl+F** to search the active assistant’s four most recent completed
exchanges. Type up to 64 characters. Each matching exchange appears once,
newest first. **F1–F4** open the corresponding answer. In the reader **F1**
cycles through nonempty fenced code blocks and back to the whole answer.
**F2** copies the current view. A code copy keeps the original whitespace
including any final newline and omits the fences. Use Command on macOS.

Completed answers style headings, standalone bold titles, bullets, quotes and
fenced code. Copying a reply preserves its original Markdown. For local files
like `src/main.rs:12` or `[startup](src/main.rs#L12)`, click **Open** below
the answer. Compiler columns and line ranges open at the first line.
**Ctrl+L** (Command+L on macOS) browses references in the current
reply or the full transcript, newest answer first. Select with Left and Right,
press Enter to open, then use Up and Down for 32-line sections and Page Up or
Page Down to scroll. Escape returns to the conversation.

**Ctrl+I** (Command+I on macOS) shows the next request. Check the assistant,
project access, draft size, history count and staged items. Source and
diagnostics each allow 4096 UTF-8 bytes. Application summaries allow 1024
ASCII bytes. **F1** cycles previews. **F2 in the context list** removes
the marked item. Escape returns to chat. Close discards unsent previews.

For an ordinary question you can combine one source selection, one diagnostic
selection and one frozen application snapshot. Run tests first. With items
staged, **Ctrl+T** goes straight to retained output and cannot start a run.
Use **Ctrl+P** or **Ctrl+L** to select more context. **F2 in a source or
diagnostic view** stages those lines. Remove a duplicate before replacing
it. An edit request requires an empty list.

Read every preview from the top with Page Down. If you skipped a section,
page back up and review it. Invisible Unicode formatting characters are
shown as escapes in the preview. The original selection goes to the assistant.

For multiple items, read each preview through the end, then press **F2 in
chat** to mark it reviewed. Check the send label for the full list. Changes
to the list or preview layout require fresh review. **Ctrl+Enter** sends
the question with reviewed items once. Plain Enter keeps them local. A
failed or cancelled turn keeps the draft and open previews for deliberate
retry. History contains completed questions and answers. An answer can
quote attached data.

In the engine, Codex can receive state or a window image. In the context list use **F3** for state or **F10** for a window image. Claude accepts selected source and diagnostic text.

**Ctrl+P** (Command+P on macOS) opens Project files from idle chat. Check
the source root and operation first. **F6** steps through long roots and
confirms the listing on the last page. Use only trusted local projects.
In Git this runs the displayed read-only `git ls-files` command, including
tracked files and untracked files allowed by standard ignores. Git failure
stops browsing. Outside Git, a local scan skips nested worktrees and trees
with ignore files. An ancestor ignore file blocks scanning. In a plain
project **F3** on the last preview page accepts an exact relative path
instead of listing. Hidden, generated, linked and common sensitive paths
are filtered. File names alone cannot detect every secret.

Type a case-sensitive path substring. **F2** switches to literal content
search within that filter. Press Enter to search, then use arrows or page
keys and Enter to open a result. Click a row to open, click a source line
to select and Shift-click to extend. Escape returns to results, then chat.
**F5** prepares a new listing for approval. Refresh after changes to files
or ignore rules. **F1** requests cancellation. A blocked filesystem call
can delay cancellation. Queries and results stay in memory in this view.
Review selected lines before sending.

Queries allow 256 UTF-8 bytes. Listings stop at 20,000 entries or 2 MiB
of names. Plain scans descend at most 32 directories. Searches stop at
64 MiB or 200 matching lines. Each operation has a 15-second deadline.

The viewer reads relative source and documentation paths under the active project directory.
Use trusted projects on Linux, macOS or Windows. The viewer skips fenced examples, hidden paths, parent traversal,
URLs, symlinks and unsupported extensions. Each answer contributes up to 16
distinct references. Files must be UTF-8 text up to 512 KiB. Long lines show
512 characters and an ellipsis. Clipped lines cannot be sent. Opening a file
stays local. Paging through the file preserves your selection.

Use Ctrl+Up/Down to move one line and Shift+Up/Down to extend the selection.
**F2** stages a question about those lines. **F3** stages an edit request.
Check the preview and write your prompt. **Ctrl+Enter** (Command+Enter on
macOS) sends the relative path, range and selected lines once, up to 4096
UTF-8 bytes per selection. F7 removes the visible item. Use Page Down to reach the end of a long preview. Replies can quote source
and travel with history. Closing chat keeps a pending edit request available
for review when you return. A malformed proposal keeps the source and prompt
for retry.

Use **Ctrl+P** or **Ctrl+L** again and **F3** for up to four disjoint
ranges. The order in **Ctrl+I** binds each replacement to a local selection.
Review each preview with **F2** before sending. Multiple targets require a
JSON array of replacement strings in order. One surrounding untagged or
json code fence is allowed. Each string can use up to 4096
decoded bytes. The whole reply including JSON escaping must fit 32768 bytes.
An empty string deletes that selection. Unchanged targets are skipped.

In a multi-target proposal **F3 Next** advances pages. On the last page,
even for a single-page change, **F3 Omit** excludes that change. Use
**F2 Include** to keep it. Review each composed file separately.
**F4** goes back. **F1** returns the question and unwritten targets for
revision. **F2** on a file review skips that file. Previous writes remain
on disk after a failure or cancellation. Use **F3** after saving to
continue to the next file. Reply history includes rejected proposals.

Only an edit request can open a proposed replacement. For one target, a single complete
untagged fenced block supplies the new lines. Adjacent fence lines propose
deletion. Review the quoted, escaped
old and new lines with **F3**, then check the destination and press **F6**
to write. **Esc** discards an unconfirmed proposal. No commands run on
approval. Use one writer at a time. The app compares file identity and
contents again before atomic replacement, but cannot lock out a racing
writer. It preserves ordinary permissions and consistent LF or CRLF endings.
Read-only and multiply linked files cannot be edited. On Unix, a change of
owner or group blocks replacement. Avoid files that depend on extended
attributes, ACLs or Windows ownership and special file attributes. A new file
may lose those settings. Wait for the save result. F6 can retry a transient
failure with the same replacement.

**Ctrl+U** (Command+U on macOS) opens the newest source undo record.
This assistant keeps the latest edit for each of up to four files in memory.
A fifth file evicts the oldest record. **F2 Next file** cycles between records.
Review the reverse diff with **F3** and confirm with **F6**. Undo restores
the previous contents only if the saved file is unchanged. A successful
restore removes that record. Reset clears them all. Records stay out of
snapshots, handoffs and provider messages.

## Finding tools in F8

Choose **Open tools** or press **Ctrl+K** (**Command+K** on macOS)
from idle chat. Check the assistant and source root. Use Up and Down
or Home and End to select a row, then Enter to open it. With the mouse,
select the row and choose Open. Read the explanation for an unavailable
action. Escape returns to chat without changing the draft.

The directory opens existing views. Choose Build, check and test for
the command preview, then F2 for the list. Git inspection and working
in a Git-backed project each require confirmation. Source undo has
its own review. App previews stay local until explicitly shared.
Open Sessions to switch, preview a transfer or recover a parked draft.
Review attachments before sending. Ordinary questions use Enter.

## Local Git review

Use **Ctrl+G** (Command+G on macOS) with no attachment or pending work.
Check the repository and source root. **F6** authorizes local inspection.
Use trusted repositories and one writer. Git reads local configuration.
The assistant receives no Git status, diff or commit message.

Use Up and Down to select a changed file. The two status columns describe
the index and working tree. **Enter** opens its staged and unstaged changes,
including full untracked text. **F3** advances pages, **F4** goes back,
**Enter** opens the current source. **F1** returns from source to the diff or from the diff to the list.
Esc returns to chat. **F5** refreshes status. Only supported source files
inside the project appear. Private names, hidden paths and build outputs
are excluded. An incomplete diff cannot be approved.

At the end of review choose **F2 Stage**, then **F6** to stage the entire
file. **F5** refreshes the list. **F3 Unstage** on the last diff page and
**F6** return an unchanged F8 entry to its prior index state, leaving the
working file alone even after another edit. Review both versions first.
Use **F4 Release all** from the list then **F6** to forget ownership without changing Git. Independent staging is protected. An index, branch or
repository change can release F8 ownership. Reset and application exit
also forget ownership. These actions leave Git staging intact.

The file list offers **F2 Commit** for up to eight files staged by this
assistant’s F8 session. Unstage unwanted entries before proceeding.
Enter a single-line subject, press Enter, review every page with **F3**,
then **F6** creates the local commit. Other staged changes stay staged.
Wait for the result. After an interruption, inspect the branch and index
before retrying. Never remove a lock without checking for its owner.

Writes require an ordinary Unix worktree with an existing local branch
and regular, unfiltered text files. Unsupported conversions, mode changes,
renames, deletions, conflicts and in-progress operations may block writes.
Use the repository workflow for active hooks, signing, independent review
and working-set wiki gates. F8 declines commits it cannot validate.
There is no push or remote operation.

## Local verification

**Ctrl+T** (Command+T on macOS) previews workspace tests. **F2** opens
Development commands. Use Up and Down to choose, then Enter to preview.

| Operation | Scope | Timeout |
| --- | --- | --- |
| Workspace tests | All workspace tests with default features | 10 min |
| Filtered tests | One test-name substring across the workspace | 10 min |
| Check | Type-check the workspace | 30 min |
| Build | Debug workspace build | 30 min |
| Clippy | All targets, warnings treated as errors | 30 min |
| Formatting check | Check workspace formatting without rewriting source | 3 min |

Filtered tests accept 1–96 ASCII bytes of letters, digits, underscores
and paired Rust path separators such as `module::test_name`. A successful
exit without a passing libtest count shows “No matching test verified”.
The unverified result is retained. If capture stops before a passing count
is available, “Test count unknown” preserves the previous result instead.
Esc in the list returns to the previous preview.

Review the arguments and working directory. **F6** advances long previews.
Only the final **F6** runs the operation. The runner looks for Cargo.toml
in the source root and then its immediate parent. It checks the workspace
with `cargo locate-project --workspace --locked --offline` before running.
A different root blocks the operation. Open the Cargo workspace root to retry.

Use trusted projects only. Cargo dependency fetching is offline. Build
scripts and tests can read files, write files and access the network with
your permissions. **F1** cancels. Closing the command view also requests
cancellation. Wait for the previous run to stop before starting another.
Page Up and Page Down scroll the last 16 KiB of combined output.
Edits and assistant replies never launch commands.

A build leaves the running application and its unsaved work open. It cannot
replace the running code or reconstruct live state. Save work before manually
relaunching. On Windows the Build action uses `target/f8-build` to avoid
overwriting a running executable.

To revisit workspace tests, open **Ctrl+T** and press **F3**. To revisit
the most recent other operation, preview any other command and press **F3**.
Each assistant keeps both results and their line selections in memory for
the current project and workspace. Check the operation name and directory.
Source may have changed since the run. A cancelled, timed-out or blocked
attempt leaves the last completed result available.

**F4** in the command preview clears the displayed previous result. While
diagnostics are staged, **F4** clears their retained result and keeps the
staged lines and draft. Resetting chat clears that assistant’s results.
Results stay out of saved snapshots. Closing the application forgets them.

After the run, **Up/Down** moves one line and **Shift+Up/Down** extends
the selection. The cursor uses `>` and other selected lines use `+`.
Page Up and Page Down scroll without moving the selection.
**F2** stages just those lines (up to 4096 UTF-8 bytes).
Check for secrets in the preview. Plain Enter in the message field keeps
the attachment local. **Ctrl+Enter** (Command+Enter on macOS) sends it
with your question once. **F7** discards the preview. An answer may quote diagnostics in later history.
A diagnostic question cannot request a replacement.

**F4** cycles through relative compiler and panic locations such as
`--> src/my file.rs:12:4`. **Enter** opens the current location inside the
source project, even when Cargo ran from its parent. **Esc** returns
to your selection. To fix a line, check the current source, use **F3**
to stage an edit request and review the proposed diff as above. After
saving, reopen **Ctrl+T** and confirm with **F6** to test again.

**Ctrl+J** opens local history in idle chat without attachments.
Choose **F1 Save**, **F2 Restore** or **F3 Delete**, then **F6** to confirm.
**Esc** returns to chat. Saving replaces one plaintext snapshot per assistant
and project directory. Nothing saves or loads automatically. The file includes the
project path and up to four completed question and answer pairs. Drafts,
searches and attachments stay out, but answers may quote sensitive context.
Restore needs an empty conversation and preserves the unsent draft.
The next send includes the restored turns. Reset clears the live chat and
draft. Delete removes the saved file and leaves the live chat alone.

Files live under `insiculous-f8` in `$XDG_STATE_HOME` (default
`~/.local/state`) or Windows `%LOCALAPPDATA%`. Use trusted local storage.

Only completed replies receive code styling. Start a fence with at least three
backticks or tildes and optionally a language name. Close with the same marker
at least as many times. An unclosed block ends with that reply.

## Edit a multiline question

**Shift+Enter** adds a line without sending. The field wraps to the panel width
and grows to six visible rows when space permits. The cursor stays in view.
Up and Down move between visual rows once you start editing. Home and End
move to the ends of the whole prompt.

Drag across the prompt or hold Shift while moving the cursor to select text.
**Ctrl+A** selects the whole draft. Type or paste to replace the selection.
Backspace and Delete remove the selected text.

Drag the left edge to resize the panel. **Ctrl+-** narrows it, **Ctrl+=**
widens it, and **Ctrl+0** restores the default width. The width lasts for
the window. Wrapping never inserts line breaks into the message.

## Copy and paste text

Use these shortcuts in an idle F8 conversation. On macOS use Command in
place of Ctrl. The scene tools and session chooser have separate controls.

- **Ctrl+V** inserts clipboard text at the cursor. Review it before pressing
  Enter, especially when an attachment is ready. Tabs display as four spaces.
  Sending preserves tabs and uses LF
  for line breaks. If the result would exceed 8192 UTF-8 bytes, the entire
  paste is refused and the draft stays intact.
  The clipboard is read in the background. Wait for confirmation before sending.
  Changing the draft, switching sessions or losing focus cancels a pending paste.
- **Ctrl+C** copies selected text or the entire draft. With an empty prompt it copies the
  displayed reply in the reader or the latest completed reply in the transcript.
- **Ctrl+Shift+C** copies that reply even when a draft is present. The
  draft and any attachment stay in place. The reply can quote earlier context.

## Preview application context

With chat open, press **F7** for state or **F10** for a window image. Wait for
the preview, check it, then press Ctrl+Enter with a question. Press the same key
again to remove the attachment. Remove it before choosing the other kind. Closing
the panel discards unsent attachments. Closing during a send cannot recall it.

- **State** shows UTC time, frame number, entity count, simulation delta and window size in physical pixels.
  The editor adds play mode, scene dirty status, selection count and the primary
  entity's numeric identity, local position, scale and rotation in radians.
  Missing dimensions, non-finite numbers and magnitudes above one billion
  read as unavailable to bound the size of each decimal field.
  The two local pins compare final entity counts and peak simulation
  deltas (B minus A). Clamping limits these timing measurements.
  Pins stay out of F7. No filenames,
  names, scripts, logs or arbitrary component values are included.
- **Window** copies one rendered frame without the chat overlay. It includes
  all other visible editor text and game UI. Check it for private content.
  The preview uses the same pixels sent to the provider, scaled to fit.
  Capture requires a copyable RGBA or BGRA surface and at most 64 MiB of
  padded readback storage. The PNG fits within 1024 by 768 and 4 MiB.

A successful request consumes its attachment. A failed send leaves it ready
to retry while chat stays open. Attachments are excluded from subsequent
requests, although the assistant's answer may describe the attachment and
remain in conversation history. Use F9 then F6 to clear that history.

## Select a session or hand off an exchange

Each window starts fresh. The last four completed turns travel with the
next question. A failed turn keeps the draft for manual retry.

Open **F5** in idle chat. The chooser identifies the project, active
assistant and number of completed turns. **F1** switches without copying
anything. Remove attachments first. Wait for any pending work.

Read an older answer with Ctrl+Page Up before opening F5 to choose its
exchange. Otherwise the latest completed exchange is selected. **F3**
from the chooser reuses the exact question in an empty draft. Finish
recall first. No attachment or permission comes with the question.

**F2** previews the selected question and answer for the other assistant.
Check for secrets, including attachments quoted in a reply. **F3** in
this preview copies the displayed text into the other assistant’s draft.
Nothing is sent until you send the draft yourself. Escape cancels.
The destination needs an empty draft and history. The preview converts
CRLF to LF and tabs to four spaces. For text beyond printable ASCII
and line breaks, over 8192 bytes or too long to display in full, use
F1 and write a summary.

**F9** lists what the current assistant will lose. **F6** confirms,
Escape cancels. Reset leaves manual checkpoints and actual Git staging
alone. On project change the new chat starts without the old history.
**F5** then **F4** restores the oldest parked draft for that assistant.
With two parked drafts, recover one before continuing. Review private
details and shorten oversized messages before sending. Replacing a
document cancels a pending reply, even with chat closed. The question
may already have reached the provider.

Codex starts in the editor project directory. For games the directory is
the asset base, stripping a final `assets` component. Use trusted projects.
Codex can read files there and send context to its service.

Claude requires a `claude` executable on PATH with `--safe-mode`. Sign in
with the Claude CLI or set `ANTHROPIC_API_KEY`. The CLI uses your home
directory to find its login. Claude may see your account email. Subscription
chats count toward plan limits and API keys can incur API charges.

Claude receives text only. The bridge runs it in a temporary working
directory with tools, MCP servers and session persistence disabled. Safe
mode skips customizations such as CLAUDE.md. Managed policies and managed
plugin hooks may still apply. The bridge does not copy Codex credentials.
If unavailable, use F5 then F1 to return to Codex. No automatic retries.

For a game using the path dependency, run `cargo run --features engine_core/harness`
from its checkout. The overlay uses the game's UI font. The native debug feature
is off by default and excluded from standard release and WebAssembly builds.
The keyboard overlay leaves the simulation running. It does not pause gamepads.

## Manual bridge smoke test

Run `python3 scripts/harness_bridge.py` from the same checkout.

With a configured account, paste these lines one at a time into the process.
Each message invokes the provider and may incur usage. Expect two replies,
the second recalling "apricot", followed by a reset acknowledgement.

```json
{"id":1,"message":"Remember the test word apricot. Reply OK."}
{"id":2,"message":"What was the test word?"}
{"id":3,"reset":true}
```

End input to exit. For an offline test run `python3 -B scripts/test_harness_bridge.py`.

## Client contract

For the standalone bridge use dedicated UTF-8 JSON Lines pipes on a worker thread. Send one request at
a time. Each line must fit in 8,454,144 bytes including LF. Supply an unsigned
32-bit integer id and either a nonblank message (up to 8,192 UTF-8 bytes) or
a reset. A message can carry an ASCII `context` summary up to 1,024 bytes
and, with it, an optional `png_hex` string. The bridge writes image bytes to
a private temporary file for the CLI, removing it when the turn finishes.
A message can alternatively carry `source` with a `text` string of 1–4096
UTF-8 bytes and a boolean `propose`. This text includes the relative location.
A standalone `diagnostics` string of 1–4096 UTF-8 bytes replaces all other
attachment fields for a question about test output.
The bridge never opens a source path or applies a replacement. Unknown fields are rejected. Read exactly one line per request.

- A reply carries the same id and a `reply` string (up to 32,768 bytes before
  JSON escaping). Display it as text. Never forward it to the editor command API.
- Reset returns the id and `"reset":true`. It runs in order and cannot cancel a turn.
- Errors carry an `error` code and the id, or null when the frame or id cannot
  be read. Check framing for `invalid_request`, `frame_too_large` or
  `message_too_large`. Check CLI installation for `unavailable`, and sign-in
  and CLI compatibility for `provider_failed`. Retry explicitly after
  `timeout`, `empty_reply` or `reply_too_large`. EOF means disconnected.

The native panel uses a private `--panel --stream` variant. Each worker
sends one message with a `history` array of up to four confirmed text pairs
(`question`, `answer`). The frame allowance grows to cover JSON escaping of
those pairs. Zero or more matching `delta` frames precede the terminal
`reply` or `error`. Replace provisional text with the final reply. Dropping
the request closes stdin and discards any queued output, even a late success.
The next request gets a separate pipe.

## Context and limits

Each Codex turn starts a separate ephemeral CLI invocation in the read-only shell
sandbox with user configuration ignored and apps and plugins disabled. The
bridge resends the last four successful exchanges held in memory. Reset clears
that in-memory history. It cannot erase provider records or resume a terminal session.
The provider can read project files and send context to its service. Only use
trusted checkouts and prompts appropriate for that service.

The timeout is 120 seconds. On POSIX the bridge stops the launcher's process
group on timeout, cancellation or panel process exit. Windows uses `taskkill /T` to stop
the provider tree. The bridge never executes editor actions.

## Pin recent gameplay

Enable recording separately in a native debug build. It runs locally without
Python or a provider account.

```sh
INSICULOUS_BOOKMARKS=1 cargo run --features harness --example hello_world
```

Press **F12** during play to pin the last 300 completed frames (about five
seconds at 60 fps). Play continues. Press **F8** to compare A and B in the
panel, removing any attachment preview first. Page Up and Page Down scroll.
A third pin replaces the oldest. Compare frame ranges, simulated duration,
peak simulation delta, entity counts and input totals. The engine clamps
simulation delta, so the peak can understate a wall-clock stall.
The change compares two rolling window peaks. When the windows overlap,
both can contain the same stall. Invalid timing leaves entity counts visible.

Remove any pending or visible attachment preview to use these panel controls.

- **F11** saves the available pins under `target/gameplay/` in the original
  working directory. The engine checkout ignores this folder. Export is
  synchronous and uses a new file for each save. Non-finite values such as
  NaN cause an explicit error before any file is written.
- **F6** in the panel clears both pins and rolling history. Recording resumes
  immediately. Existing files remain. F9 then F6 only resets chat.

The recorder sees gameplay events after chat capture, including physical
keys, pointer coordinates, gamepad input and focus loss. Keys typed in game
or editor fields can reveal text. Keep exports private. They are never
attached to chat automatically, but the CLI can read files in its workspace.
Each frame includes window size, simulation delta, post-step time scale and
entity count. At most 64 events per frame are saved. Excess events still
reach the game and appear in the lost count.

For a trusted local fixture enable both `engine_core/harness` and
`engine_core/test-support` in a native debug test. With a configured
`GameHarness`, call `game.replay_bookmark(&bytes, 0)?` for A or use index 1
for B. It rejects lost input before advancing and returns the frame count
on success. It drives the same frame and key callbacks as a headless step,
including repeat flags, with the virtual audio clock advanced by each delta from the last harness step.
Use a matching starting state, including held controls, bindings, RNG,
startup cards and prior game state. A rolling window cannot reconstruct
those or recover the exact ordering of resizes between frames.

On Iroh, a debug run of `cargo test -p engine_core --features harness
measure_full_window_cost -- --nocapture` averaged 553 ns per capture over
10,000 warmed frames with 64 mouse moves each, and 162 microseconds per pin
over 100 pins. Frame and event buffers held 771,264 bytes with both pins
full. This measures recorder work, excluding allocator overhead, rendering,
file export and the game's own update.

## Review edits in a terminal

From a trusted engine checkout, run the companion in an interactive terminal.
It asks before building the native debug editor and opening the project.
Omit `--edits` for read-only chat and listing. Plain replies always stay text.

```sh
python3 -B scripts/harness_edits.py examples --edits
```

The terminal owns a separate Codex conversation. It reads from the engine
checkout, even for an external scene project. The CLI can send files to its
service. Only your instructions and the proposal format go into the question.
The companion keeps four successful exchanges in memory across editor launches.
Use `/reset` to clear them or `/quit` to exit. The F8 sessions end with the window.

1. Use `/list` to find a live ID. In a saved scene try
   `/rename 18 suggest a name for the player`, substituting the ID.
   Check the project, scene, entity, old name and proposed name. Enter the
   fresh code to approve or press Enter alone to decline. A new scene, Play,
   an intervening API request or a changed name invalidates the preview.
   Ctrl+Z in the editor undoes the rename. Save explicitly to keep it.
2. Close the editor yourself. Find the line containing `let title =` in
   `src/bin/editor.rs`. Try `/source 52 prefix the window title with Test`
   using the actual one-based line number. Proposals must be a single
   printable ASCII JSON string after decoding. Review the escaped byte
   strings, including indentation. The companion preserves LF and CRLF.
3. Approving the source preview writes that line, runs the workspace tests,
   builds and launches the editor for the same project. **These steps run
   code as you.** Use a trusted single-writer checkout. The companion checks
   file identity and all bytes before atomic replacement and between stages.
   There is no filesystem lock against a simultaneous writer. It refuses
   redirected or hard-linked source. Other files are outside this check.
4. If testing or building fails, the edit stays on disk and launch stops.
   Use `/undo` with the editor closed to preview the reverse change and
   approve the same test and launch steps. Only the most recent source
   change is reversible and only while this terminal session lives.
   Ask about your last exchange to check continuity. The editor opens
   the project's first scene as usual.

Ctrl+C during a command returns to the prompt with chat and source undo
intact. An editor response has 30 seconds to arrive. A failed startup stops
that child. If a running editor stops responding or produces malformed
output, the terminal disconnects and leaves the window open. Check for
any pending change and save work there before closing it. Quitting the
terminal also leaves an open editor window alone.

Offline checks use `python3 -B scripts/test_harness_edits.py` and
`cargo test -p editor_integration --features harness api::approval`.

## Third-party scene tools (native debug editor)

Use a trusted checkout. Build with `cargo build --features editor,harness --bin editor`.
Neither option below needs the general-purpose `--api` pipe. Both are off by default.
Open a saved scene in Edit mode. Each proposal records at most one undo step.
The editor compares the inspected values again on approval. Reloading, replacing
the scene or entering Play invalidates a snapshot even if you return to Edit mode. Save explicitly to keep changes.

### Try the local adapter

On Unix, from the engine root with Python 3 available, run

```sh
INSICULOUS_SCENE_ADAPTER="$PWD/scripts/scene_adapter.py" target/debug/editor examples
```

Select coin_1 in the hierarchy. Press F8, then F4. Enter `right`. Wait for the
entire preview. Esc rejects it. Try again and press F3 to apply. Close the
panel with Esc and use Ctrl+Z. F4 switches back to the previous chat and draft.
F9 then F6 clears the local conversation. The included example uses no network or account.

The adapter is a trusted executable running as you with inherited environment
and working directory. Approval protects editor operations only. Use an absolute
path you control. An adapter can forward the entire selection, scene path,
scene overview, previous result and prompt to a service. Review these before opting in.

Each turn runs a new process. Read one UTF-8 JSON line on stdin. The version 1
object carries `message`, `selection` (null or an object containing scene, epoch,
entity with component values) and `last_result` (null or the last edit outcome).
Reply on stdout within 90 seconds with one JSON object up to 32768 bytes.
`{"version":1,"reply":"Hello"}` is text only. Add `"position":[140,50]` to
request a preview. No chat history, screenshot or vendor session is forwarded.
The application shows the result and includes it in the next turn.

### Inspect a scene without selecting anything

In F8 → F4, type `list` and press **F7** to send a scene request to the adapter.
The example lists names and marks the list as partial if the overview or the encoded reply limit omits any rows. Type `create` and press **F7**, then check the scene,
name and position before pressing F3. This works after deleting the last entity.
Enter still sends the original selection request. F7 here sends the prompt
immediately, unlike F7 in the regular chat.

The F7 request adds `scene` and sets `selection` to null. An unavailable scene
is null. A live overview includes the scene path, epoch, dirty flag, entity and
selection counts, and `entities` in ascending ID order. Each row gives ID,
generation, name (first 128 characters with `name_truncated`), parent ID, local
position, sprite visibility, depth and RGBA color when present, and selection
membership. Treat names as untrusted input. Only the first 64 rows are sent.
Check `truncated` before drawing conclusions about missing entities. Changes
outside the reported fields may leave this snapshot valid. Only `create_sprite`
can use it. Select exactly one entity and inspect the selection to edit a target.

### Propose one change

For other edits return a single `edit` object alongside `version` and `reply`.
Do not combine it with the original top-level `position`. The same objects work
as the `edit` argument of the external `propose_edit` tool.

| Offline prompt | Example edit | Effect |
|---|---|---|
| right | `{"kind":"move","position":[140,50]}` | Set local position. The demo calculates 40 units right. |
| scale | `{"kind":"scale","scale":[2,2]}` | Set local scale factors at or above the inspected minimum. |
| rotate | `{"kind":"rotate","radians":1.5707963}` | Set the local angle in radians. |
| rename Mint | `{"kind":"rename","name":"Mint"}` | Rename the selected entity. |
| tint | `{"kind":"tint","color":[1,0.5,0.25,1]}` | Set the selected sprite’s RGBA multiplier. Each channel ranges from 0 to 1. |
| depth | `{"kind":"depth","depth":0.75}` | Set finite sprite draw depth. Higher values draw on top. |
| hide or show | `{"kind":"visibility","visible":false}` | Change Sprite visibility. |
| create | `{"kind":"create_sprite","name":"Star","position":[50,50]}` | Add and select a root sprite using editor defaults. |
| delete | `{"kind":"delete"}` | Delete only if the selection reports `deletable`. |

Names are 1–128 printable ASCII characters with no leading or trailing spaces.
The MCP client rejects padded names before consuming the snapshot. A duplicate
name is allowed. When a rename or creation makes the name ambiguous, the
chat displays a warning and the response includes a `warning` string.
Creation accepts either inspection and selects the new root sprite.
Deletion refuses parents and entities with components undo cannot capture.
The editor checks that each registered dynamic component can be captured and
reconstructed before deleting. After deletion the response has a null selection. Inspect the scene to create again. A missing component or unchanged value has no effect.

Scaling an entity with a collider uses the gizmo’s shape rules. The ratio of
new to old scale changes the absolute collision dimensions and local offset.
One undo restores both transform and collider. Invalid ratios and dimensions
that overflow are refused before mutation.

### Connect an external chat on Unix

Choose a new, absolute directory under a private parent for each window.
The editor creates it with mode 0700. For example on Linux use

```sh
INSICULOUS_SCENE_DIR="$XDG_RUNTIME_DIR/demo-scene" target/debug/editor examples
```

Configure an MCP stdio client to launch `python3 -I /absolute/path/to/scripts/scene_mcp.py /absolute/path/to/demo-scene`.
Use the same expanded directory as the editor. Both environment options can
be set together. Trust local processes running as your account. They can read
the selection and scene overview through this socket. A crash can leave the directory behind.
Choose a fresh name on restart.

One client at a time. Call `inspect_scene` or `inspect_selection` with an empty object, then
`propose_edit` with the returned integer `snapshot` and one `edit` object. The
original `propose_move` still accepts a `snapshot` and `position` pair. Press
F8 then F4 in that editor to review. Allow up to 120 seconds for the decision.
After a timeout check the scene before retrying. Keep the editor visible so
frames continue. No auto-save, file access verbs or raw command forwarding.

A client without MCP can open `editor.sock` in that directory and exchange
UTF-8 JSON lines in order, one outstanding request per connection. Each
request fits in 4096 bytes including LF. Example requests follow. Replace
the sample snapshot with the one returned on that connection.

```json
{"version":1,"tool":"inspect_selection"}
{"version":1,"tool":"propose_edit","snapshot":1,"edit":{"kind":"rename","name":"Mint"}}
```

A reply contains `scene` or `selection` with `snapshot` for inspection, `applied` and
`selection` for success, or `error`. Inspect again after a proposal.

Run `python3 -B scripts/test_scene_tools.py` for offline adapter and MCP checks.
On Unix the client test needs permission to bind a temporary private socket.
