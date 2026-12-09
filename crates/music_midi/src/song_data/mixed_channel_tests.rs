use midly::num::u15;
use midly::{Format, MidiMessage, Smf, Timing, TrackEventKind};

use super::*;
use crate::error::EditError;
use crate::test_support::*;

fn exported_note_ons(bytes: &[u8], source_track: usize) -> Vec<(u64, u8, u8)> {
    let smf = Smf::parse(bytes).expect("export parses");
    let mut tick = 0;
    let mut note_ons: Vec<_> = smf.tracks[source_track]
        .iter()
        .filter_map(|event| {
            tick += u64::from(event.delta.as_int());
            match event.kind {
                TrackEventKind::Midi {
                    channel,
                    message: MidiMessage::NoteOn { key, vel },
                } if vel.as_int() > 0 => Some((tick, key.as_int(), channel.as_int())),
                _ => None,
            }
        })
        .collect();
    note_ons.sort_unstable();
    note_ons
}

fn note_with_key(song: &SongData, key: u8) -> NoteImage {
    let id = song.tracks()[0].units()[0]
        .notes
        .iter()
        .find(|note| note.key == key)
        .expect("the second channel's note exists")
        .id;
    song.note_image(id).expect("the note has an image")
}

#[test]
fn an_edit_keeps_its_channel_through_live_undo_export_and_original_undo() {
    let mut song = read(&mixed_channel_bytes());
    let unedited = song.write_smf().expect("writes");
    let note = note_with_key(&song, 64);

    let original = song.set_pitch(&[note.id], 65).expect("edits");
    let live = song.set_velocity(&[note.id], 80).expect("edits again");
    song.restore_notes(&live).expect("undoes the second edit");
    let exported = song.write_smf().expect("writes");

    assert_eq!(exported_note_ons(&exported, 0), vec![(0, 60, 0), (0, 65, 5)]);
    assert!(!song.note_image(note.id).expect("exists").original_pair);
    song.restore_notes(&original).expect("undoes the first edit");
    assert_eq!(song.write_smf().expect("writes"), unedited);
}

#[test]
fn same_track_assignment_is_a_noop_and_other_part_edits_keep_their_channels() {
    let mut song = read(&mixed_channel_bytes());
    let unedited = song.write_smf().expect("writes");
    let note = note_with_key(&song, 64);

    song.assign_part(&[note.id], 0).expect("same track is valid");
    assert_eq!(song.note_image(note.id), Some(note));
    assert_eq!(song.write_smf().expect("writes"), unedited);

    let moved = song.move_notes(&[note.id], 96).expect("moves");
    assert_eq!(song.note_image(note.id).expect("exists").channel, 5);
    assert!(exported_note_ons(&song.write_smf().expect("writes"), 0).contains(&(96, 64, 5)));
    song.restore_notes(&moved).expect("undoes the move");
    assert_eq!(song.write_smf().expect("writes"), unedited);

    let assigned = song.assign_part(&[note.id], 1).expect("reassigns");
    assert_eq!(song.note_image(note.id).expect("exists").channel, 1);
    assert!(exported_note_ons(&song.write_smf().expect("writes"), 1).contains(&(0, 64, 1)));
    song.restore_notes(&assigned).expect("undoes the assignment");
    assert_eq!(song.write_smf().expect("writes"), unedited);

    let added = song
        .add_note(
            0,
            NewNote {
                tick: 0,
                key: 67,
                velocity: 70,
                duration_ticks: 96,
            },
        )
        .expect("adds");
    assert_eq!(song.note_image(added).expect("exists").channel, 0);
    let reassigned = song.assign_part(&[added], 1).expect("reassigns the addition");
    song.restore_notes(&reassigned).expect("undoes the reassignment");
    assert_eq!(song.note_image(added).expect("exists").channel, 0);
}

#[test]
fn restoring_an_image_refuses_a_channel_that_cannot_belong_to_the_track() {
    let mut song = read(&mixed_channel_bytes());
    let note = note_with_key(&song, 64);
    let mut invalid = note;
    invalid.channel = 16;
    assert_eq!(
        song.restore_notes(&[invalid]),
        Err(EditError::ChannelOutOfRange { channel: 16 })
    );
    assert_eq!(song.note_image(note.id), Some(note));

    let bytes = smf_with_timing(
        Format::SingleTrack,
        Timing::Metrical(u15::new(384)),
        &[vec![(0, note_on(0, 60, 100)), (96, note_off(0, 60))]],
    );
    let mut type_zero = read(&bytes);
    let note = note_with_key(&type_zero, 60);
    let mut mismatched = note;
    mismatched.channel = 5;
    assert_eq!(
        type_zero.restore_notes(&[mismatched]),
        Err(EditError::NoteChannelMismatch {
            track: note.track,
            channel: 5,
        })
    );
    assert_eq!(type_zero.note_image(note.id), Some(note));
}
