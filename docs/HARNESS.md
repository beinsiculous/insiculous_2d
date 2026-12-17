# Native Harness chat

From the engine checkout, run either command with Python 3 and a signed-in
Codex CLI on PATH. On Windows the launcher expects `python`, elsewhere `python3`.

```sh
cargo run --features editor,harness --bin editor -- examples
cargo run --features harness --example hello_world
```

Press **F8** to open chat and **Enter** to send. Arrow keys, Home, End,
Backspace and Delete edit the prompt. Page Up and Page Down scroll. Press F9
to reset the conversation or Escape to close. Closing preserves the draft
and lets a pending request finish. After an error, edit the draft or press
Enter to retry. Plain chat attaches no snapshot, screen or audio.

## Preview a single attachment

With chat open, press **F7** for state or **F10** for a window image. Wait for
the preview, check it, then press Enter with a question. Press the same key
again to remove the attachment. Choosing the other kind replaces it. Closing
the panel discards unsent attachments. Closing during a send cannot recall it.

- **State** shows UTC time, frame number, entity count and simulation delta.
  The editor adds play mode, scene dirty status, selection count and the primary
  entity's numeric identity and local position when available. No filenames,
  names, scripts, logs or arbitrary component values are included.
- **Window** copies one rendered frame without the chat overlay. It includes
  all other visible editor text and game UI. Check it for private content.
  The preview uses the same pixels sent to the provider, scaled to fit.
  Capture requires a copyable RGBA or BGRA surface and at most 64 MiB of
  padded readback storage. The PNG fits within 1024 by 768 and 4 MiB.

A successful request consumes its attachment. A failed send leaves it ready
to retry while chat stays open. Attachments are excluded from subsequent
requests, although the assistant's answer may describe the attachment and
remain in conversation history. Use F9 to clear that history.

The CLI works from the process launch directory, which may differ from the
project opened in the editor. Use trusted checkouts. It can read files there
and send context to the provider. Switching scenes does not reset history.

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

Use dedicated UTF-8 JSON Lines pipes on a worker thread. Send one request at
a time. Each line must fit in 8,454,144 bytes including LF. Supply an unsigned
32-bit integer id and either a nonblank message (up to 8,192 UTF-8 bytes) or
a reset. A message can carry an ASCII `context` summary up to 1,024 bytes
and, with it, an optional `png_hex` string. The bridge writes image bytes to
a private temporary file for the CLI, removing it when the turn finishes.
No attachment path is accepted. Unknown fields are rejected. Read exactly one line per request.

- A reply carries the same id and a `reply` string (up to 32,768 bytes before
  JSON escaping). Display it as text. Never forward it to the editor command API.
- Reset returns the id and `"reset":true`. It runs in order and cannot cancel a turn.
- Errors carry an `error` code and the id, or null when the frame or id cannot
  be read. Check framing for `invalid_request`, `frame_too_large` or
  `message_too_large`. Check CLI installation for `unavailable`, and sign-in
  and CLI compatibility for `provider_failed`. Retry explicitly after
  `timeout`, `empty_reply` or `reply_too_large`. EOF means disconnected.

## Context and limits

Each turn starts a separate ephemeral CLI invocation in the read-only shell
sandbox with user configuration ignored and apps and plugins disabled. The
bridge resends the last four successful exchanges held in memory. Reset clears
that local history. It cannot erase provider records or resume a terminal session.
The provider can read project files and send context to its service. Only use
trusted checkouts and prompts appropriate for that service.

The timeout is 120 seconds. On POSIX the bridge stops the launcher's process
group on timeout or panel process exit. Windows uses `taskkill /T` to stop
the provider tree. The bridge
does not stream partial answers or execute editor actions.
