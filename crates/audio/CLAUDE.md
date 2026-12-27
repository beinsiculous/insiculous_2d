# Audio Crate — Agent Context

Audio playback via rodio, in three seams: **the device** (the output connection, its
web gesture gate and the master/sfx/music buses), **recorded sound and music** (sound
effects and one recorded music track, decoded from files), and **the song** (a MIDI file
and its `.mid.ron` sidecar played by `music_midi`'s conductor, with triggers and beat
queries). This is the only crate that names rodio. Each play of a recorded sound is an
instance (`PlaybackId`) that can be stopped and re-mixed — volume and a live stereo pan —
on its own. **The crate knows no scene and no space**: the scene's `SoundEmitter`
(`ecs`) and its spatial mix — distance attenuation and pan from the main camera — live in
`engine_core`'s `sound_emitters.rs`, which plays through this crate's instance API.

Browser output asks CPAL for its Web Audio host by name at the first activation
gesture: CPAL's default host panics in a browser without Web Audio, the named one
returns the existing device-initialization error. Native output uses rodio's default-device search.

## Files
- `manager/mod.rs` — **the device**: `AudioManager`, its output (`enable_output`, the
  disabled and gesture-gated modes), sound loading and SFX playback (`play_with_settings`
  mints the `PlaybackId`; a loop plays through `LoopSource`, and each `ActiveSound` keeps
  its loop's slot and the format of what it plays), `play_source` (any rodio `Source` on a
  bus), `update`/`update_at`, and the `PendingMusic` slot both kinds of music share.
- `manager/reload.rs` — **the reload**: `reload_sound(handle, bytes)` replaces a loaded
  sound's bytes behind its handle, decoded once on the calling thread and pulled to their
  end — streamed and dropped when no loop will take them, kept as the buffer the loops read
  when one will, so the audio thread decodes nothing at the boundary and a reload nothing
  plays holds no decoded copy (a stream that does not open or yields no sample is
  `DecodeError`, the old bytes kept; an unknown handle `InvalidHandle`); a same-format loop
  takes the new bytes at its next boundary through its slot, a loop whose channels or rate
  change is restarted on a fresh sink under its own `PlaybackId`, volume, pan and speed —
  started before the old sink is stopped, so a start that fails leaves the old loop playing,
  never silence under a trusted id — and the returned `SoundFormatChange` says so; a
  one-shot finishes on the old bytes. Tests in
  `manager/reload_tests.rs`.
- `recorded_sound.rs` — `RecordedSound`, the one way a file's bytes become samples: rodio's
  decoder with NaN silenced and every sample clamped to −1..=1, since a float WAV can hold
  either and one NaN breaks everything mixed with it.
- `loop_source.rs` — `LoopSource`, a looping recorded sound that can be handed new bytes:
  rodio's `Repeat` shape (two `Buffered` clones of one decode) plus a `LoopSlot` the frame
  thread fills, `try_lock`ed only when a pass runs out — a replacement there becomes the pass
  every later one restarts from; a slot held at the boundary plays the old pass once more.
  Same format only: rodio rebuilds its resampler at a span's end from what the source
  reports, which is the old pass until the slot is taken.
- `manager/playback.rs` — **each playing instance**: `stop_playback`, `set_playback_mix`
  (base volume under the sfx bus and master, and the pan), `is_playing`, and the playbacks
  a disabled manager holds (`HeldPlayback`): a loop until it is stopped, started by
  `enable_output` beside pending music; a one-shot until the next `update`.
- `pan_source.rs` — `PanSource`, a recorded sound's live stereo pan: the pan read from a
  `PanLevel` (an f32 bit pattern in an atomic, the bus gains' idiom) once a frame; mono
  doubled, stereo panned channel by channel, more channels passed through; **unity at
  centre** (`left = min(1, 1 − pan)`, `right = min(1, 1 + pan)`), so a centred play is
  sample for sample what it was without the adapter.
- `manager/music.rs` — **recorded music** (play/stop/pause/resume), `MusicRequest` and
  `music_request` (the track last asked for, while pending or playing, for a host that stops
  it and asks again) and the volume buses (`update_all_volumes`, which also hands the music
  and sfx gains to a playing song).
- `manager/song.rs` — **the song**: `play_song`, `prepare_song`, `play_song_in_memory`,
  `play_song_in_memory_at(song, tick)`, `trigger`, `deactivate_source`,
  `stop_all_sources`, `set_asset_base`; `playing_song` (the live playback's `Arc<Song>` —
  playing, paused or at its end — `None` without one, for a dead output and while a song
  waits for the web's gesture), `song_closure` (the cache's current closure and its
  `last_attempted`, what a host's file watcher watches) and `song_missing_paths` (the file the
  latest preparation could not find, what the host marks expected absent); `SongPosition`, `SongSnapshot`,
  `SONG_SAMPLE_RATE` (what a position's `latency_samples` count at); the deck and the playback state (its
  generation, its looping flag, its parked replacement), the commands waiting for room,
  `update_song` (the virtual clock, the retries, the dead-output check, the edges, then the
  replacement), the dead-output path.
- `manager/song/transport.rs` — the transport and the queries: `stop_song`, `pause_song`,
  `resume_song`, `seek_song(beat)` (the edges told to wait for it to land),
  `set_song_looping` (the flag a replacement carries), `is_song_playing`, `song_ended`,
  `song_position`, `song_snapshot`, `beat_crossed`.
- `manager/song/replace.rs` — **the song replaced at a bar line**:
  `replace_song_at_seam(path)` reads the `.mid` and the `.mid.ron` on the frame (a missing
  one is an error at the call) and hands them, with a copy of the decoded-file cache, to a
  worker thread that prepares the song as `play_song` does; `replace_song_in_memory_at_seam`
  loads a built song's conductor there. The result comes back over a channel the deck owns
  and `update` takes it in — the worker's decodes merged into the cache, a failed one's
  with its attempted paths, so only a changed file is decoded and `play_song` never waits — and parks it as a `PreparedPlayback`. Every
  request takes the next id and drops the parked one; a result older than the latest
  request, or for another playback generation, is dropped unread. The swap is due on the
  first update after its arrival whose edges cross a bar (a loop's wrap included), at once
  for a paused song or one stopped at its end, and at the end of a running song that
  reaches it — never while a host seek is in flight, whose landing takes a stationary song's or a staged one instead; it carries the old position's bar and fraction to the same bar of the new
  song, builds the new source as `start_song` does, re-sends the transport — the requested
  play state, the looping flag — the flush floor and the waiting lifecycle commands, and
  adopts the song, the bindings, the handle, the meters and the edges as one transition.
  Superseded and retired songs are dropped on a thread of their own. On wasm32 there is no
  thread: the preparation runs at the call and takes the same path. `SongReplacement`
  (`Swapped`, `Refused`, `Failed`, `Dropped`) is drained with `take_song_replacements`.
  **What it costs**: the position runs ahead of the sound by the device's buffer, so at the
  frame after the bar line the old source has already rendered the downbeat; the swap cuts
  it and the new source starts past the notes that began on the bar line — the new score's
  downbeat is skipped once per save, and the triggers of the swap frame, sent to the old
  source, are lost with it once per save.
- `manager/song/replace/landing.rs` — where a replacement lands: a song's bars (the last
  clamped to its end, the count with a partial last bar), the same place in the new song
  (the fraction clamped inside the bar, then the bar modulo the new count for a looping
  transport, then `None` for a bar the new song lacks), the commands that start the new
  conductor there.
- `manager/song/virtual_clock.rs` — the arithmetic of a song with no device: wall time to
  whole frames, the remainder carried, `LONGEST_VIRTUAL_STEP`.
- `manager/song/load.rs` — a song's dependency closure through `common::vfs` (the `.mid`,
  the `.mid.ron`, every SoundFont and sample, each refused by size before it is read),
  `ResourceMetadata` filled in, validation, the conductor built; `DependencyCache`
  (decoded SoundFonts and samples by path, kept fresh by the file's `ChangeStamp` where the
  filesystem keeps one and by a content fingerprint where it does not; `Clone` shares every
  decode, `for_worker` and `merge` are a replacement's round trip; `last_attempted`, every
  path the latest `prepare` read or tried to, success or failure, which `merge` takes from
  the worker's copy and `merge_failed` takes with a failed preparation's decodes, both
  closures kept; `last_missing`, the file a failed preparation could not find, told from the
  `NotFound` the read returned); `SongProblem`, `SONG_FILE_BYTE_LIMIT` (256 KiB), `SOUND_FONT_BYTE_LIMIT`
  (48 MiB).
- `manager/song/edges.rs` — `Subdivision` and the beat edges latched each update; `reseed`,
  the host's seek awaited by its command ordinal until it lands (nothing counts while it is
  in flight), a fresh conductor's empty reading skipped, and the hand-over to a replacement.
- `manager/song/heard.rs` — the same edges, each queued with the instant its boundary reaches
  the speaker (`output_latency` from the device's pull, less how far into the pull it lies); a seek drops what waits.
- `manager/song/telemetry.rs` — what a game reads for its logic and its reports:
  `song_label` (the label the slot's song was requested with while pending, playing or
  paused; `None` once it ended or its output died, which nothing reaps), `song_request` (the
  path it was asked for by under the same filter, `None` for a song built in memory), `take_song_maxima`
  (`SongMaxima`: the source's longest render and drain gap swapped to zero, so each report
  is its own window) and `SongSnapshot::log_line` (the one `conductor=on` line the example
  and the games print).
- `conductor_source.rs` — `ConductorSource`, the conductor as a rodio `Source`: one
  64-frame block rendered per pull at its own instant, the bus gains read from two atomics
  per block, `SourceReadings` (limited samples, the frames not yet handed out, render
  cost, the drain gap).
- `conductor_source/limiter.rs` — the peak limiter: a gain lowered ahead of a peak (the
  rendered block is its look-ahead) and let back up after, so nothing passes
  `LIMITER_THRESHOLD` (0.9); `LIMITER_ATTACK_SECONDS` (1 ms), `LIMITER_RELEASE_SECONDS`
  (80 ms).
- `sound.rs` — `SoundHandle` (Copy id), `PlaybackId` (one playback, Copy, never reused),
  `SoundSettings` (builder: volume/speed/looping/pan), `Bus`.
- `sample_loader.rs` — `load_sample_pcm(path)` / `decode_sample_pcm(bytes)`: a sample
  instrument's WAV, refused by its size before it is read, read through `common::vfs` and
  decoded with rodio's WAV decoder into `music_midi::OwnedPcm`; `SampleProblem`,
  `SAMPLE_BYTE_LIMIT` (4 MiB). Tests in `sample_loader/tests.rs`.
- `test_support.rs` — test-only: the sine fixtures, a hand-built song in a temporary
  asset directory.

## Pitfalls and their guard tests
| Pitfall | Guard Test |
|---|---|
| A hidden page's game runs on: what it starts while suspended starts held, before any frame, and what it pauses then stays paused at the resume | `src/manager/suspension_tests.rs a_sound_started_while_suspended_waits_for_the_resume`, `src/manager/suspension_tests.rs what_the_game_pauses_while_suspended_stays_paused`, `src/manager/suspension_tests.rs a_song_started_while_suspended_waits_for_the_resume` |
| A phone puts the application away with everything playing: `suspend` holds every sink and the song, and `resume` plays on only what it held, so music the game had paused stays paused | `src/manager/suspension_tests.rs music_the_game_had_paused_stays_paused`, `src/manager/suspension_tests.rs a_song_plays_on_only_if_the_suspension_paused_it` |
| `AudioOutput`'s `device: MixerDeviceSink` must be kept alive; dropping it kills all audio playback | — none |
| `AudioManager` on wasm32 must start disabled because browsers gate audio behind a user gesture, enabling on first user interaction | `src/manager/tests.rs test_enable_output_keeps_handles_ids_buses_and_pending_music_whatever_the_outcome` |
| Clamping volume and speed at point of use: `SoundSettings` fields are public, so out-of-range volume or speed must be clamped before reaching sinks | `src/manager/tests.rs test_sound_settings_clamp_volume_to_unit_range_and_floor_speed_at_a_tenth` |
| A pan inside the loop freezes at the first pass's value, because the loop buffers its input's samples: a looping play wraps `LoopSource` in the pan, never the reverse | — none |
| A reloaded sound reaches what already plays by kind: a looping instance takes its new bytes at its next boundary, its pass in progress never cut and never waiting on the frame thread (a slot held at the boundary plays the old pass again); a one-shot finishes on the old bytes its sink holds; new bytes of another channel count or sample rate restart each loop at once under its own id instead, since the boundary would convert one span as the old format; a header with no body behind it is refused, the old bytes kept | `src/manager/reload_tests.rs a_filled_slot_lets_the_old_pass_finish_whole_and_every_later_pass_is_the_new_sound` `src/manager/reload_tests.rs a_slot_held_at_the_boundary_plays_the_old_pass_again_and_is_taken_at_the_next` `src/manager/reload_tests.rs a_stereo_or_forty_eight_kilohertz_replacement_is_told_apart_from_a_same_format_one` `src/manager/reload_tests.rs a_header_with_no_body_or_bytes_that_do_not_decode_are_refused_and_the_old_bytes_kept` |
| One contract with or without a device: a disabled manager mints a `PlaybackId` and reports a loop playing until it is stopped and a one-shot ended at the next `update`; before the web's gesture a loop is held, survives a failed `enable_output`, starts on a good one with the mix set while it waited, and a one-shot from before the gesture is dropped | `src/manager/tests.rs without_a_device_a_loop_plays_until_stopped_and_a_one_shot_ends_at_the_next_update` `src/manager/tests.rs a_loop_played_before_the_gesture_is_held_through_a_failed_enable_and_starts_on_a_good_one` |
| A centred pan passes every sample untouched — a default play is what it was before the pan existed — and a pan out of range is clamped, a non-finite one centred | `src/pan_source.rs a_centred_play_passes_every_sample_untouched` `src/pan_source.rs a_pan_beyond_the_range_is_clamped_and_a_non_finite_one_centred` |
| Unloaded sound handle must be rejected and its ID never recycled | `src/manager/tests.rs test_unloaded_handle_is_rejected_and_its_id_is_never_recycled` |
| Missing audio files produce IO errors while corrupt data produces decode errors naming the file | `src/manager/tests.rs test_missing_files_are_io_errors_and_undecodable_data_is_a_decode_error_naming_the_file` |
| A sample file's byte limit is checked by its size before it is read, the decoder's rate and channels before its samples, and the decode stops one frame past 10 s, so nothing oversized is read or built only to be refused | `src/sample_loader/tests.rs a_file_over_four_mebibytes_is_refused_by_its_size_before_it_is_read` `src/sample_loader/tests.rs a_file_over_four_mebibytes_is_refused_before_it_is_decoded` `src/sample_loader/tests.rs a_wav_outside_the_sample_limits_is_refused_naming_the_limit` |
| WAV is the only pitched-sample import, told by its RIFF header and never by its name: a file called `.wav` may hold anything, and rodio decodes more formats than the import supports | `src/sample_loader/tests.rs a_stream_that_is_not_wav_is_refused_naming_wav_whatever_the_file_is_called` |
| rodio hands on a float WAV's NaN and over-full samples as it finds them; `RecordedSound` silences or clamps them, for playback and for a sample instrument alike | `src/sample_loader/tests.rs a_float_wav_carrying_nan_decodes_finite`, `src/recorded_sound.rs a_sample_no_speaker_can_play_is_silenced_or_clamped_and_the_rest_pass_untouched` |
| Every sample-loader error names the path, an unreadable file included (unlike `IoError`) | `src/sample_loader/tests.rs a_file_that_cannot_be_read_is_an_error_naming_its_path` |
| A host that silences a game's music at boot needs what was asked for to ask again: `music_request` is the track's path and volume while it is pending or sounding, `None` after `stop_music`, after a song took the slot, or once its sink emptied — a song's counterpart is `song_request`, the path it was asked for by, `None` for one built in memory | `src/manager/tests.rs the_request_names_a_pending_or_playing_track_and_nothing_once_stopped_or_replaced_by_a_song` `src/manager/song/tests.rs a_song_taking_the_slot_clears_the_recorded_tracks_request` `src/manager/song/tests/telemetry.rs the_request_is_the_path_a_song_was_asked_for_by_and_nothing_for_one_built_in_memory` |
| A song and a recorded track share one music slot: playing either stops the other, and before the web's gesture the last request of either kind is the one pending; a pending song is not playing and has no position | `src/manager/song/tests.rs a_song_and_a_recorded_track_share_one_pending_slot_the_last_request_winning_through_the_gesture` |
| A disabled manager is one of two things: gesture-gated (the web) holds a song pending, headless (tests, `GameHarness`, no device) plays it on a virtual clock advanced by `update()`'s wall time, capped at one second an update | `src/manager/song/tests.rs without_a_device_a_playing_song_advances_by_the_wall_time_between_updates` |
| Beat edges are counted on the published sample by integer boundaries and latched once an update: a long gap reports one crossing, not a flood; a wrap reports its downbeat, a seek back nothing | `src/manager/song/tests.rs beat_edges_count_every_boundary_once_and_a_ten_beat_gap_reports_one_crossing` `src/manager/song/tests.rs a_loop_wrap_reports_its_downbeat_and_a_seek_back_reports_nothing` |
| A seek the host sent is no crossing, forward or back. The conductor applies it at a block boundary, so a reading taken in `seek_song` is the old position and a forward seek would count from it: the edges are told the seek's ordinal among the commands the host sent and wait for the conductor's `commands_applied` to reach it, counting nothing while it is in flight and re-seeding on the reading after the one that shows it applied — the conductor publishes its counters before its position, one atomic at a time, so the showing reading may pair the new count with the old position. The sequencer's `reconstructions` would not do: a loop wrap or a resume raises them too, and two seeks sent before a block renders would collapse into one landing. A parked replacement never swaps while a seek is in flight — the old conductor holds the seek, and a swap would lose it — and where the seek lands a paused song's preparation or a staged refusal is taken (a song stopped at its end, whose seek moved nothing, takes it stopped at the new end), while a running song's un-staged one waits for its next bar line | `src/manager/song/tests/replace.rs a_seek_sent_after_the_preparation_arrived_is_no_crossing_forward_or_back` `src/manager/song/tests/replace.rs a_seek_sent_before_the_preparation_arrives_moves_the_swap_to_the_bar_after_it_lands` `src/manager/song/tests/replace/seeks.rs a_seek_accepted_but_not_yet_applied_defers_a_paused_swap_and_the_landing_takes_it` `src/manager/song/tests/replace/seeks.rs back_to_back_seeks_before_a_block_renders_count_nothing_between_them` `src/manager/song/tests/replace/seeks.rs a_staged_refusal_is_taken_where_a_seek_lands` `src/manager/song/tests/replace/seeks.rs a_seek_on_a_song_stopped_at_its_end_lands_the_replacement_stopped_at_the_new_end` `src/manager/song/tests/replace/seeks.rs a_seek_after_a_swap_is_no_crossing_and_the_next_beat_counts` |
| A replacement wins by request order, never by finish order: each request drops the parked preparation, and a result older than the latest request, or prepared for a playback since stopped or replaced by `play_song`, is dropped unread and reported `Dropped` | `src/manager/song/tests/replace.rs the_newer_request_wins_when_it_finishes_first_and_the_older_is_dropped` `src/manager/song/tests/replace.rs a_preparation_for_a_song_stopped_before_it_arrives_is_dropped` `src/manager/song/tests/replace.rs stop_song_drops_a_parked_preparation` |
| A stationary transport swaps at once: a paused song at its held position, by the same bar and the same fraction of it — of a partial last bar's own length — and a song stopped at its end stopped at the new end, so a seek or a replay plays the new score | `src/manager/song/tests/replace.rs four_four_to_three_four_keeps_the_bar_and_its_proportion` `src/manager/song/tests/replace.rs a_partial_last_bar_takes_the_fraction_of_its_own_length` `src/manager/song/tests/replace.rs a_ticks_per_quarter_change_maps_by_the_bar_not_by_the_tick` `src/manager/song/tests/replace.rs a_song_stopped_at_its_end_takes_the_replacement_stopped_at_the_new_end` |
| A running song that does not loop, in a bar the new song lacks, refuses the swap and plays on; the preparation stays staged — no bar line retries it — and the next pause, the song's end or a seek's landing takes it | `src/manager/song/tests/replace.rs a_running_song_past_the_new_songs_end_refuses_and_its_end_takes_the_staged_preparation` `src/manager/song/tests/replace/seeks.rs a_staged_refusal_is_taken_where_a_seek_lands` |
| A replacement's conductor publishes zeros until it renders a block, so the frame that swapped would read bar 0 and a song stopped at the new end as playing, and `song_label` and `song_request` would name it: the queries answer from the landing until the first block. A paused song in a bar the new song lacks is paused at the new end, not ended — `Seek`, `Play` and `Pause` land in one drain, a fresh conductor being stopped | `src/manager/song/tests/replace/queries.rs before_the_new_conductors_first_block_the_position_is_the_landing` `src/manager/song/tests/replace/queries.rs before_the_new_conductors_first_block_a_song_stopped_at_the_end_still_reads_ended` `src/manager/song/tests/replace/queries.rs a_paused_song_in_a_bar_the_new_song_lacks_is_paused_at_the_new_end_not_ended` |
| A swap adopts the song, its binding table, its handle, its meters and its edges as one transition, so a trigger after it resolves against the new sidecar; a looping transport takes the bar modulo the new song's bar count, and a loop of a bar or less swaps at its wrap | `src/manager/song/tests/replace.rs a_reordered_binding_is_resolved_against_the_new_song_after_the_swap` `src/manager/song/tests/replace.rs an_added_action_is_unknown_before_the_swap_and_plays_after_it` `src/manager/song/tests/replace.rs a_shorter_looping_song_takes_the_bar_modulo_its_own_bar_count` `src/manager/song/tests/replace.rs a_loop_of_one_bar_or_less_swaps_at_its_wrap` |
| The replacement's virtual clock runs from the update that swapped it, which the old source already played to: started at `Instant::now()`, a song driven by `update_at` replayed the gap and crossed a bar early | `src/manager/song/tests/replace.rs a_tempo_change_lands_in_the_same_bar_and_the_next_bar_comes_at_the_new_tempo` |
| The worker prepares on a copy of the cache and the frame takes its decodes back, so a bank-only edit decodes exactly the bank and `play_song` never waits on a preparation's decode | `src/manager/song/tests/replace.rs a_bank_only_edit_decodes_exactly_the_bank_again` |
| `prepare` keeps its closure only on success, so the paths a failed one attempted — the missing sample a hand-edited sidecar names — are kept apart as `last_attempted` and come back with a failed preparation's cache: without them a host watching `song_closure` would never see the file arrive; the one it could not find is `last_missing`, so the host marks it expected absent from the loader's knowledge, not from a look at the disk | `src/manager/song/tests/loading.rs a_failed_preparations_missing_sample_joins_the_closure_and_the_song_plays_on` `src/manager/song/tests/loading.rs a_song_that_loads_reports_its_bank_and_sample_as_its_closure_and_itself_as_playing` |
| Transport, deactivations and flushes a full queue refuses wait in the manager and go first, in order, from `update()`; a trigger is refused while one waits, so it never overtakes them | `src/manager/song/tests.rs transport_a_full_queue_refuses_waits_and_is_sent_in_order_before_any_trigger` `src/manager/song/tests.rs ten_thousand_triggers_never_lose_a_deactivation_a_flush_or_a_pause` |
| A song started part way (`play_song_in_memory_at`) carries its tick in the ready song, and `start_song` sends `Seek` before `Play`, so it starts there whether it starts now or after the web's gesture and never publishes a position before it | `src/manager/song/tests.rs a_song_started_part_way_publishes_no_position_before_its_start` |
| `is_song_playing` is false for a song that ended, a paused one and a dead one alike; `song_ended` is what tells the end of a song that does not loop from an output that died | `src/manager/song/tests.rs a_song_played_to_its_end_has_ended_and_one_stopped_or_looping_has_not` |
| A song that played to its end or whose output died is no song to a caller deciding whether to request music: nothing reaps the playback, so `song_label` filters both, while a paused song is a live one another caller holds | `src/manager/song/tests/telemetry.rs the_label_names_a_pending_playing_or_paused_song_and_nothing_once_it_ended_died_or_stopped` |
| The source's two maxima are cumulative `fetch_max` atomics, so a hitch at boot sat in every later line: `take_song_maxima` swaps zero into both and returns what they held (a `fetch_max` racing the swap may lose a smaller spike in that instant, never a larger one) | `src/manager/song/tests/telemetry.rs taking_the_maxima_returns_what_they_held_and_leaves_zeros_for_the_next_window` |
| Each song gets a conductor of its own, built on the game thread, so a song change neither allocates on the audio thread nor lets an old binding index reach the new song; the flush floor is the one thing carried, sent after `Play` | `src/manager/song/tests.rs a_song_change_carries_the_flush_and_the_next_trigger_reactivates_under_a_new_epoch` |
| A song's whole closure is loaded and checked before the playing song is touched, in disabled mode too; every refusal names the song, the sidecar entry and the path | `src/manager/song/tests/loading.rs a_missing_sample_a_missing_bank_or_an_oversized_file_is_refused_and_the_song_plays_on` `src/manager/song/tests/loading.rs a_missing_sidecar_is_refused_naming_it_without_touching_recorded_music` |
| The recorded path keeps the same rule: `play_music` reads and decodes before it stops anything, so a missing or undecodable track leaves a playing or pending song (and the playing track) alone | `src/manager/song/tests/loading.rs a_recorded_track_that_fails_to_load_leaves_a_playing_or_pending_song_alone` |
| Decoded SoundFonts and samples are cached by path and kept fresh by the file's change stamp (length and modified time, one metadata call and no read) or, where the target keeps no modified time (the web), by a fingerprint of its bytes: an edit at the same path decodes again, an unchanged file never does, and a song built in memory shares them. A file rewritten at the same length inside the filesystem's modified-time granularity (ext4 counts nanoseconds, FAT two seconds) keeps its stamp and is not decoded again — the Conductor panel never rewrites a bank or a sample in place | `src/manager/song/tests/loading.rs unchanged_files_are_decoded_once_and_a_file_changed_at_its_path_is_decoded_again` `src/manager/song/tests/loading.rs a_song_built_in_memory_shares_the_decoded_files_of_the_song_on_disk` `src/manager/song/load.rs a_matching_stamp_is_fresh_without_reading_the_file` `src/manager/song/load.rs without_a_stamp_a_file_is_kept_fresh_by_its_content` |
| The song's output is dead when its conductor is gone (the device let the source go, or a send finds no receiver): the song stops with one warning, and every later call sees it stopped | `src/manager/song/tests.rs a_dead_output_stops_the_song_with_one_warning_and_every_later_call_sees_it_stopped` |
| The background is mixed at the music gain and the instruments at the sfx gain inside the source, master on the sink: music at 0 keeps triggers audible, sfx at 0 mutes them, and the clock runs at both | `src/conductor_source/tests.rs music_at_zero_keeps_triggers_audible_and_sfx_at_zero_mutes_them_while_the_clock_runs` |
| The limiter turns the gain down, it never bends the waveform: a stateless soft knee clipped a held key's four-times-full-scale mix into distortion. It falls at the attack rate ahead of a peak it has seen in the block, holds every sample at 0.9, and lets the gain back up to exactly unity | `src/conductor_source/tests.rs a_loud_passage_is_turned_down_ahead_of_it_never_past_the_threshold_and_let_back_up` `src/conductor_source/tests.rs the_limiter_holds_the_worst_case_storm_at_its_threshold_with_every_sample_finite` `src/conductor_source/tests.rs a_quiet_stream_passes_the_limiter_untouched` |
| The limiter's gain is kept as its reduction: stepped towards one in f32 the gain stalls short of unity and the limiter never lets go | `src/conductor_source/tests.rs a_loud_passage_is_turned_down_ahead_of_it_never_past_the_threshold_and_let_back_up` |
| A sample voice plays at `SAMPLE_VOICE_LEVEL` (a fifth of the recording) before its gain, so a key held on a sample instrument sits near one held on a preset instead of at twelve times it | `src/conductor_source/tests.rs a_key_held_on_a_sample_instrument_plays_near_the_level_of_one_held_on_a_preset` |
| `latency_samples` counts only what this engine holds — the frames of the current block not yet handed out; the device's buffer lies beyond and is not known | `src/conductor_source/tests.rs the_frames_of_a_block_not_yet_handed_out_are_what_the_latency_counts` |
| A device pull is rendered at once and heard one to two buffers later, so a visual on `beat_crossed` leads its sound: `beat_heard` queues each crossing with its due instant. A position moved back by the latency would fall into the pass before a loop's wrap and stand still between pulls | `src/manager/song/tests/heard.rs each_beat_is_heard_once_the_latency_after_it_across_a_loop_wrap` `src/manager/song/tests/heard.rs a_boundary_waits_longer_the_later_in_the_devices_pull_it_lies` |
| An update notices a crossing up to a frame, or a hitch, after the device took it: the latency runs from the pull the source stamps, not from the update | `src/manager/song/tests/heard.rs the_latency_runs_from_the_devices_pull_and_not_from_a_late_update` `src/conductor_source/tests.rs a_pull_stamps_when_the_device_took_frames` |

## Key Types & Behavior
- `AudioManager::new_or_disabled()` — never fails; *disabled* mode (no audio
  device) still loads/validates sounds; sound and recorded-music playback no-ops. In
  disabled mode `play_music*` returns `Ok` but `is_music_playing()` stays `false`
  (documented). **A song is the exception:** a headless disabled manager plays it on
  a virtual clock advanced by `update()` (capped at one second an update), so
  `is_song_playing()` is `true` and `song_position()` moves; a gesture-gated one holds
  it pending. Neither query is a probe for a device — `is_enabled()` is.
  On wasm32 it ALWAYS starts disabled and gesture-gated (browsers gate audio
  behind a user gesture).
- `enable_output()` (H7, Aug 2026) — upgrades a disabled manager to a real
  output device; no-op `Ok` when already enabled, `Err` leaves it disabled
  and fully functional. Sounds loaded while disabled keep their handles/ids;
  bus volumes carry over; music issued while disabled — a recorded track or a
  song — is remembered (`pending_music`, one slot, last request of either kind
  wins, cleared by `stop_music` or `stop_song` for its own kind) and starts on a
  successful enable; a song playing on the virtual clock moves to the device.
  The engine calls this from the first user activation gesture on the web
  (`engine_core/src/game/web.rs`); `new()` is `disabled()` + `enable_output()?`.
- Path-based loads (`load_sound`, music, songs) read through `common::vfs` —
  std::fs natively, the prefetched in-memory map on the web — so the same path
  API works on both targets. Recorded music decodes from an in-memory `Cursor`
  (eager, like all audio here).
- Sound bytes cached as `Arc<[u8]>`; each play decodes from
  `Cursor<Arc<[u8]>>` — no buffer copy per play. `reload_sound(handle, bytes)` swaps the
  Arc behind the same handle (`manager/reload.rs`).
- Volume model: sink volume = `base * bus * master`, re-applied to all live
  sinks (music + SFX + sources) by `set_master_volume` / `set_sfx_volume` / `set_music_volume`.
  A song's sink carries master alone; its music and sfx gains reach the source
  as f32 bit patterns in two atomics, read once a block.
- `play_source(source, Bus::Music | Bus::Sfx)` plays any caller-built
  `Source<Item = f32>` until it ends, its sink kept so bus and master changes
  reach it (base volume 1.0). Disabled mode drops the source unpulled and returns `Ok`.
- Clamping happens at point of use (`clamp_volume` 0..=1, `clamp_speed` floor
  0.1) because `SoundSettings` fields are public.
- `play(handle)` / `unload(handle)` take `SoundHandle` by value (Copy);
  `play_with_settings(&handle, settings)` keeps a reference (external callers). Both
  return the instance's `PlaybackId`, minted in disabled mode too.
- `stop(handle)` stops all active instances of one sound, a held loop included. Unknown
  handles are a no-op. `stop_playback(id)` stops one instance; `set_playback_mix(id,
  volume, pan)` re-derives its sink volume as `update_all_volumes` does and writes its
  pan; `is_playing(id)` is true until its sound ends (`update` frees it) or it is stopped.
- **Disabled mode keeps a ledger** (`held_playbacks`): a loop reports playing until
  stopped and starts from `enable_output` exactly as pending music does — its handle,
  settings and pan kept, the mix set while held carried over; a one-shot reports ended at
  the next `update`, and one played before the web's gesture never starts.
- **Pan** (`SoundSettings::pan`, `with_pan`, default 0) is live: the playing source reads
  it once a frame. Clamped to −1..=1 where it is read, like volume; recorded music and
  `play_source` are not panned.
- Music: `play_music` / `play_music_with_volume` loop forever. No crossfade.
- **Songs.** `play_song(path)` reads `path` and `<path>.ron`; the sidecar's
  SoundFont and sample paths are relative to `set_asset_base` (the game's asset
  directory, which `engine_core`'s runner sets from `GameConfig::asset_base` when it
  builds the manager; the working directory until set). Every song renders at 44.1 kHz
  in a conductor of its own (the device's mixer resamples). `trigger(action,
  source)` resolves the action through a table built at load and stamps the
  trigger with `common::clock::Instant::now()`; an unbound action is
  `AudioError::UnknownAction` naming it. `song_position()` reports the start of
  the next block — where a scheduled trigger fires, up to 63 frames ahead of the
  frame playing — and `latency_samples` beyond it. `beat_crossed(Subdivision)`
  reads the edges the last `update()` latched; `beat_heard(Subdivision)` the ones
  that reached the speaker, by `output_latency()`. `stop_song` stops the sink, which
  drops the source and its conductor.
- Errors: file-read failures are `AudioError::IoError` (`#[from] io::Error`);
  undecodable data is `DecodeError`; `LoadError` reserved for non-IO load problems;
  a sample the loader refuses is `AudioError::Sample { path, problem }`; a song
  is `AudioError::Song { song, entry, path, problem }`; `SongNotPlaying` and
  `CommandRefused` answer song calls that cannot be made.
- Sample instruments: `load_sample_pcm(path)` decodes a WAV once, before anything
  renders, into the conductor's `OwnedPcm` (8–96 kHz, mono or stereo, 1 ms–10 s,
  ≤ 4 MiB of file). Only WAV, by its RIFF header; recorded MP3/OGG still play through
  `load_sound`. The crate depends on `music_midi` with its `synth` feature: the
  conductor plays here, and its crate never does I/O.
- `unload` does not cut off already-playing instances (each holds its own Arc).

## Known Limitations (by design — current constraints, not open work)
- **No streaming for large files** — all audio loaded eagerly into memory for
  instant playback
- **No audio effects** — no reverb, echo, or other DSP; **single music track**
  at a time (no crossfade); fixed master/sfx/music buses. The song's limiter is a
  safety net, not a mastering stage: it ducks the whole mix, so one loud instrument
  turns every other one down with it.
- **`IoError` carries no file path** (`#[from] io::Error` loses it; decode
  errors include the path)
- **No AudioContext resume after tab-switch suspension (web)** — a browser may
  suspend the context in a background tab; rodio/cpal expose no resume hook,
  so audio can stay silent until reload. Accepted #8 scope cut.
- **A song's position runs ahead of the sound by the device's buffers**;
  `latency_samples` counts only the engine's own block. `output_latency()` is two of the
  buffer rodio opened the device with, and does not know what a browser's pipeline, the
  hardware or a wireless speaker adds. Two buffers was read from cpal's Web Audio and ALSA
  code; Windows and macOS are unchecked.
- Future-enhancement ideas (streaming, crossfade, DSP, generic buses, occlusion) are
  roadmap material, not debt.

Open debt lives on the Studio Board (`tech-debt` label); this crate currently
has none.

## Testing
- `cargo test -p audio` — headless (disabled mode + bytes/temp-file APIs +
  enable_output/pending music + the song seam on the virtual clock, driven by
  `update_at`). No audio device needed — enable_output tests match on the result
  and assert the invariants of whichever branch ran. The replacement's tests
  (`manager/song/tests/replace.rs`) wait for the worker with a bounded blocking receive
  and order its results themselves.
- `cargo test --release -p audio chicken_coop -- --nocapture` — the worker's preparation
  of the largest shipped instrument set (`../games/frogger`'s Chicken Coop, copied into a
  temporary folder), timed and printed; skipped with a message when the games are absent.

## Godot Oracle
- Audio architecture: `servers/audio_server.cpp`, `scene/audio/audio_stream_player.cpp`
