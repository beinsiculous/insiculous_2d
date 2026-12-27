//! Unit tests for the `.aseprite` binary decoder, compositor, and clip grammar.

use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::{
    compute_sheet_layout, sheet_columns,
    decode_aseprite, AsepriteError, MAX_FRAMES, MAX_LAYERS, MAX_TAGS, MAX_TOTAL_CELS,
};

struct LayerSpec<'a> {
    flags: u16,
    layer_type: u16,
    child_level: u16,
    blend_mode: u16,
    opacity: u8,
    name: &'a str,
}

impl<'a> Default for LayerSpec<'a> {
    fn default() -> Self {
        Self { flags: 1, layer_type: 0, child_level: 0, blend_mode: 0, opacity: 255, name: "layer" }
    }
}

#[derive(Clone)]
struct TagSpec<'a> {
    from_frame: u16,
    to_frame: u16,
    direction: u8,
    repeat: u16,
    name: &'a str,
}

struct AsepriteBuilder {
    width: u16,
    height: u16,
    color_depth: u16,
    header_flags: u32,
    transparent_index: u8,
    frames: Vec<(u16, Vec<Vec<u8>>)>,
}

impl AsepriteBuilder {
    fn new(width: u16, height: u16, color_depth: u16) -> Self {
        Self { width, height, color_depth, header_flags: 1, transparent_index: 0, frames: Vec::new() }
    }

    fn add_frame(&mut self, duration_ms: u16, chunks: Vec<Vec<u8>>) {
        self.frames.push((duration_ms, chunks));
    }

    fn build(&self) -> Vec<u8> {
        self.build_with_magics(0xA5E0, 0xF1FA, self.frames.len() as u16, false)
    }

    fn build_with_magics(
        &self,
        file_magic: u16,
        frame_magic: u16,
        declared_frames: u16,
        use_legacy_chunk_count: bool,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&file_magic.to_le_bytes());
        out.extend_from_slice(&declared_frames.to_le_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out.extend_from_slice(&self.color_depth.to_le_bytes());
        out.extend_from_slice(&self.header_flags.to_le_bytes());
        out.extend_from_slice(&100u16.to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
        out.push(self.transparent_index);
        out.extend_from_slice(&[0u8; 128 - 29]);

        for (duration_ms, chunks) in &self.frames {
            let chunk_bytes: usize = chunks.iter().map(Vec::len).sum();
            let frame_bytes = (16 + chunk_bytes) as u32;
            let count = chunks.len();
            let (old_count, new_count) = if use_legacy_chunk_count {
                (count as u16, 0u32)
            } else {
                (count as u16, count as u32)
            };
            out.extend_from_slice(&frame_bytes.to_le_bytes());
            out.extend_from_slice(&frame_magic.to_le_bytes());
            out.extend_from_slice(&old_count.to_le_bytes());
            out.extend_from_slice(&duration_ms.to_le_bytes());
            out.extend_from_slice(&[0u8; 2]);
            out.extend_from_slice(&new_count.to_le_bytes());
            for chunk in chunks {
                out.extend_from_slice(chunk);
            }
        }

        let total_size = out.len() as u32;
        out[0..4].copy_from_slice(&total_size.to_le_bytes());
        out
    }
}

fn make_chunk(chunk_type: u16, payload: Vec<u8>) -> Vec<u8> {
    let mut chunk = Vec::with_capacity(6 + payload.len());
    chunk.extend_from_slice(&((6 + payload.len()) as u32).to_le_bytes());
    chunk.extend_from_slice(&chunk_type.to_le_bytes());
    chunk.extend_from_slice(&payload);
    chunk
}

fn push_ase_string(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u16).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
}

fn layer_chunk(spec: &LayerSpec<'_>) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&spec.flags.to_le_bytes());
    payload.extend_from_slice(&spec.layer_type.to_le_bytes());
    payload.extend_from_slice(&spec.child_level.to_le_bytes());
    payload.extend_from_slice(&[0u8; 4]);
    payload.extend_from_slice(&spec.blend_mode.to_le_bytes());
    payload.push(spec.opacity);
    payload.extend_from_slice(&[0u8; 3]);
    push_ase_string(&mut payload, spec.name);
    make_chunk(0x2004, payload)
}

struct ImageCelSpec<'a> {
    layer_index: u16,
    position_x: i16,
    position_y: i16,
    opacity: u8,
    z_index: i16,
    width: u16,
    height: u16,
    compressed: bool,
    pixels: &'a [u8],
}

fn image_cel_chunk(spec: &ImageCelSpec<'_>) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&spec.layer_index.to_le_bytes());
    payload.extend_from_slice(&spec.position_x.to_le_bytes());
    payload.extend_from_slice(&spec.position_y.to_le_bytes());
    payload.push(spec.opacity);
    payload.extend_from_slice(&(if spec.compressed { 2u16 } else { 0u16 }).to_le_bytes());
    payload.extend_from_slice(&spec.z_index.to_le_bytes());
    payload.extend_from_slice(&[0u8; 5]);
    payload.extend_from_slice(&spec.width.to_le_bytes());
    payload.extend_from_slice(&spec.height.to_le_bytes());
    if spec.compressed {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(spec.pixels).unwrap();
        payload.extend_from_slice(&encoder.finish().unwrap());
    } else {
        payload.extend_from_slice(spec.pixels);
    }
    make_chunk(0x2005, payload)
}

fn raw_cel(layer_index: u16, width: u16, height: u16, pixels: &[u8]) -> Vec<u8> {
    image_cel_chunk(&ImageCelSpec {
        layer_index,
        position_x: 0,
        position_y: 0,
        opacity: 255,
        z_index: 0,
        width,
        height,
        compressed: false,
        pixels,
    })
}

fn linked_cel_chunk(layer_index: u16, target_frame: u16) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&layer_index.to_le_bytes());
    payload.extend_from_slice(&0u32.to_le_bytes());
    payload.push(255);
    payload.extend_from_slice(&1u16.to_le_bytes());
    payload.extend_from_slice(&0i16.to_le_bytes());
    payload.extend_from_slice(&[0u8; 5]);
    payload.extend_from_slice(&target_frame.to_le_bytes());
    make_chunk(0x2005, payload)
}

fn tags_chunk(tags: &[TagSpec<'_>]) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&(tags.len() as u16).to_le_bytes());
    payload.extend_from_slice(&[0u8; 8]);
    for tag in tags {
        payload.extend_from_slice(&tag.from_frame.to_le_bytes());
        payload.extend_from_slice(&tag.to_frame.to_le_bytes());
        payload.push(tag.direction);
        payload.extend_from_slice(&tag.repeat.to_le_bytes());
        payload.extend_from_slice(&[0u8; 10]);
        push_ase_string(&mut payload, tag.name);
    }
    make_chunk(0x2018, payload)
}

fn palette_chunk(palette_size: u32, first_index: u32, entries: &[(Option<&str>, [u8; 4])]) -> Vec<u8> {
    let last_index = first_index + entries.len() as u32 - 1;
    let mut payload = Vec::new();
    payload.extend_from_slice(&palette_size.to_le_bytes());
    payload.extend_from_slice(&first_index.to_le_bytes());
    payload.extend_from_slice(&last_index.to_le_bytes());
    payload.extend_from_slice(&[0u8; 8]);
    for (name, rgba) in entries {
        payload.extend_from_slice(&(u16::from(name.is_some())).to_le_bytes());
        payload.extend_from_slice(rgba);
        if let Some(entry_name) = name {
            push_ase_string(&mut payload, entry_name);
        }
    }
    make_chunk(0x2019, payload)
}

#[test]
fn wrong_magic_is_rejected_naming_the_label() {
    let mut builder = AsepriteBuilder::new(8, 8, 32);
    builder.add_frame(100, vec![layer_chunk(&LayerSpec::default())]);
    let error = decode_aseprite("bad.aseprite", &builder.build_with_magics(0xBAD0, 0xF1FA, 1, false), 4096)
        .expect_err("bad file magic");
    assert!(error.to_string().contains("bad.aseprite") && error.to_string().contains("0xBAD0"));

    let frame_error = decode_aseprite("bad_frame.aseprite", &builder.build_with_magics(0xA5E0, 0xDEAD, 1, false), 4096)
        .expect_err("bad frame magic");
    assert!(frame_error.to_string().contains("0xDEAD"));
}

#[test]
fn truncated_cel_reports_offset_and_needed_bytes() {
    let mut builder = AsepriteBuilder::new(4, 4, 32);
    builder.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        raw_cel(0, 4, 4, &[255u8; 64]),
    ]);
    let full = builder.build();
    let error = decode_aseprite("short.aseprite", &full[..full.len() - 10], 4096).expect_err("truncated cel");
    assert!(matches!(error, AsepriteError::Truncated { .. }), "{error:?}");
    assert!(error.to_string().contains("short.aseprite"));
}

#[test]
fn chunk_size_past_frame_boundary_is_rejected() {
    let mut builder = AsepriteBuilder::new(4, 4, 32);
    let mut bogus_chunk = make_chunk(0x2004, vec![0u8; 20]);
    bogus_chunk[0..4].copy_from_slice(&999u32.to_le_bytes());
    builder.add_frame(100, vec![bogus_chunk]);
    let error = decode_aseprite("oversize_chunk.aseprite", &builder.build(), 4096).expect_err("oversized chunk");
    assert!(error.to_string().contains("frame boundary"), "{error}");
}

#[test]
fn legacy_chunk_count_when_new_count_is_zero_still_parses() {
    let mut builder = AsepriteBuilder::new(2, 2, 32);
    builder.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        raw_cel(0, 2, 2, &[9, 8, 7, 255].repeat(4)),
    ]);
    let bytes = builder.build_with_magics(0xA5E0, 0xF1FA, 1, true);
    let sheet = decode_aseprite("legacy.aseprite", &bytes, 4096).expect("legacy chunk count");
    assert_eq!(&sheet.rgba[0..4], &[9, 8, 7, 255]);
}

#[test]
fn tag_grammar_and_zero_duration_rules_are_enforced() {
    let cases = [
        (100u16, TagSpec { from_frame: 0, to_frame: 2, direction: 0, repeat: 0, name: "idle" }, "'idle'"),
        (0u16, TagSpec { from_frame: 0, to_frame: 0, direction: 0, repeat: 0, name: "idle" }, "duration 0 ms"),
        (100u16, TagSpec { from_frame: 0, to_frame: 0, direction: 0, repeat: 0, name: "IdleLoop" }, "snake_case"),
        (100u16, TagSpec { from_frame: 0, to_frame: 0, direction: 4, repeat: 0, name: "idle" }, "direction"),
        (100u16, TagSpec { from_frame: 0, to_frame: 0, direction: 0, repeat: 2, name: "idle" }, "repeat"),
    ];
    for (duration_ms, tag_spec, needle) in cases {
        let mut invalid = AsepriteBuilder::new(2, 2, 32);
        invalid.add_frame(duration_ms, vec![layer_chunk(&LayerSpec::default()), tags_chunk(&[tag_spec])]);
        let error = decode_aseprite("bad_tag.aseprite", &invalid.build(), 4096).expect_err("bad tag");
        assert!(error.to_string().contains(needle), "{error}");
    }
}

/// One tag over frames of `durations`, decoded: its cells, its rate and whether it loops.
fn clip_of(durations: &[u16], direction: u8, repeat: u16) -> Result<(Vec<u32>, f32, bool), AsepriteError> {
    let mut builder = AsepriteBuilder::new(2, 2, 32);
    let tag = TagSpec { from_frame: 0, to_frame: durations.len() as u16 - 1, direction, repeat, name: "move" };
    for (index, &duration) in durations.iter().enumerate() {
        let first = || vec![layer_chunk(&LayerSpec::default()), tags_chunk(std::slice::from_ref(&tag))];
        builder.add_frame(duration, if index == 0 { first() } else { Vec::new() });
    }
    let sheet = decode_aseprite("move.aseprite", &builder.build(), 4096)?;
    let (_, clip) = &sheet.clips[0];
    Ok((clip.frame_indices.clone(), clip.fps, clip.looping))
}

#[test]
fn a_tag_that_runs_backward_or_turns_becomes_the_frames_it_shows() {
    let even = [100, 100, 100];
    let cases = [
        (1, 0, vec![2, 1, 0], true),
        (2, 0, vec![0, 1, 2, 1], true),
        (3, 0, vec![2, 1, 0, 1], true),
        // Aseprite plays a ping-pong tag with a repeat of 1 in one direction only.
        (2, 1, vec![0, 1, 2], false),
        (3, 1, vec![2, 1, 0], false),
    ];
    for (direction, repeat, frames, looping) in cases {
        let clip = clip_of(&even, direction, repeat).expect("the tag decodes");
        assert_eq!(clip, (frames, 10.0, looping), "direction {direction}, repeat {repeat}");
    }
    assert_eq!(clip_of(&[100, 100], 2, 0).expect("two frames").0, [0, 1], "two frames have no middle to repeat");
}

#[test]
fn frames_held_for_different_times_repeat_at_the_longest_step_they_share() {
    assert_eq!(clip_of(&[100, 200], 0, 0).expect("100 and 200"), (vec![0, 1, 1], 10.0, true));
    assert_eq!(clip_of(&[60, 40, 40], 2, 0).expect("a turn"), (vec![0, 0, 0, 1, 1, 2, 2, 1, 1], 50.0, true));

    let error = clip_of(&[100, 33], 0, 0).expect_err("133 cells").to_string();
    assert!(error.contains("'move'") && error.contains("1 ms step") && error.contains("133"), "{error}");
    let error = clip_of(&[100, 0], 0, 0).expect_err("a frame no one sees").to_string();
    assert!(error.contains("frame 1 has duration 0 ms"), "{error}");
}

#[test]
fn hidden_and_reference_groups_exclude_visible_descendants_but_not_siblings() {
    let mut builder = AsepriteBuilder::new(2, 2, 32);
    let red = [200, 10, 10, 255].repeat(4);
    let blue = [10, 20, 220, 255].repeat(4);
    builder.add_frame(100, vec![
        layer_chunk(&LayerSpec { flags: 0, layer_type: 1, child_level: 0, name: "hidden_group", ..Default::default() }),
        layer_chunk(&LayerSpec { flags: 1, layer_type: 0, child_level: 1, name: "hidden_child", ..Default::default() }),
        layer_chunk(&LayerSpec { flags: 1 | (1 << 6), layer_type: 1, child_level: 0, name: "ref_group", ..Default::default() }),
        layer_chunk(&LayerSpec { flags: 1, layer_type: 0, child_level: 1, name: "ref_child", ..Default::default() }),
        layer_chunk(&LayerSpec { flags: 1, layer_type: 0, child_level: 0, name: "outside_sibling", ..Default::default() }),
        raw_cel(1, 2, 2, &red),
        raw_cel(3, 2, 2, &red),
        raw_cel(4, 2, 2, &blue),
    ]);
    let sheet = decode_aseprite("hidden_group.aseprite", &builder.build(), 4096).expect("compose");
    assert_eq!(&sheet.rgba[0..4], &[10, 20, 220, 255]);
}

#[test]
fn linked_cel_resolves_earlier_frame_and_chained_link_is_rejected() {
    let mut builder = AsepriteBuilder::new(2, 2, 32);
    let pixels = [12, 34, 56, 255].repeat(4);
    builder.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        image_cel_chunk(&ImageCelSpec {
            layer_index: 0,
            position_x: 0,
            position_y: 0,
            opacity: 255,
            z_index: 0,
            width: 2,
            height: 2,
            compressed: true,
            pixels: &pixels,
        }),
    ]);
    builder.add_frame(100, vec![linked_cel_chunk(0, 0)]);

    let sheet = decode_aseprite("linked.aseprite", &builder.build(), 4096).expect("linked cel");
    assert_eq!(&sheet.rgba[8..12], &[12, 34, 56, 255]);

    builder.add_frame(100, vec![linked_cel_chunk(0, 1)]);
    let error = decode_aseprite("chained.aseprite", &builder.build(), 4096).expect_err("chained link");
    assert!(error.to_string().contains("chains"), "{error}");
}

#[test]
fn negative_cel_offset_and_large_cel_clip_cleanly_to_canvas() {
    let mut builder = AsepriteBuilder::new(4, 4, 32);
    let mut pixels = vec![0u8; 4 * 4 * 4];
    let bottom_right_offset = (3 * 4 + 3) * 4;
    pixels[bottom_right_offset..bottom_right_offset + 4].copy_from_slice(&[77, 88, 99, 255]);
    builder.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        image_cel_chunk(&ImageCelSpec {
            layer_index: 0,
            position_x: -3,
            position_y: -2,
            opacity: 255,
            z_index: 0,
            width: 4,
            height: 4,
            compressed: false,
            pixels: &pixels,
        }),
    ]);
    let sheet = decode_aseprite("neg.aseprite", &builder.build(), 4096).expect("negative cel");
    let expected_offset = 16;
    assert_eq!(&sheet.rgba[expected_offset..expected_offset + 4], &[77, 88, 99, 255]);

    let mut large_cel_builder = AsepriteBuilder::new(32, 32, 32);
    let mut big_pixels = vec![0u8; 64 * 64 * 4];
    let hit_offset = (16 * 64 + 16) * 4;
    big_pixels[hit_offset..hit_offset + 4].copy_from_slice(&[11, 22, 33, 255]);
    large_cel_builder.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        image_cel_chunk(&ImageCelSpec {
            layer_index: 0,
            position_x: -16,
            position_y: -16,
            opacity: 255,
            z_index: 0,
            width: 64,
            height: 64,
            compressed: false,
            pixels: &big_pixels,
        }),
    ]);
    let cropped = decode_aseprite("cropped.aseprite", &large_cel_builder.build(), 4096).expect("large cel");
    assert_eq!(&cropped.rgba[0..4], &[11, 22, 33, 255]);
}

#[test]
fn indexed_transparent_index_and_background_layer_opacity_rules() {
    let palette = palette_chunk(3, 0, &[
        (None, [50, 60, 70, 255]),
        (None, [200, 100, 50, 255]),
        (None, [0, 0, 255, 128]),
    ]);

    let mut normal_builder = AsepriteBuilder::new(2, 1, 8);
    normal_builder.add_frame(100, vec![
        layer_chunk(&LayerSpec { flags: 1, ..Default::default() }),
        palette.clone(),
        raw_cel(0, 2, 1, &[0, 1]),
    ]);
    let normal_sheet = decode_aseprite("indexed.aseprite", &normal_builder.build(), 4096).expect("indexed");
    assert_eq!(&normal_sheet.rgba[0..8], &[0, 0, 0, 0, 200, 100, 50, 255]);

    let mut background_builder = AsepriteBuilder::new(2, 1, 8);
    background_builder.add_frame(100, vec![
        layer_chunk(&LayerSpec { flags: 1 | (1 << 3), ..Default::default() }),
        palette,
        raw_cel(0, 2, 1, &[0, 2]),
    ]);
    let background_sheet = decode_aseprite("bg.aseprite", &background_builder.build(), 4096).expect("background");
    assert_eq!(&background_sheet.rgba[0..8], &[50, 60, 70, 255, 0, 0, 255, 128]);
}

#[test]
fn refused_blend_modes_group_opacity_z_index_indexed_opacity_and_late_palette() {
    let mut blend = AsepriteBuilder::new(2, 2, 32);
    blend.add_frame(100, vec![layer_chunk(&LayerSpec { blend_mode: 1, name: "mult", ..Default::default() })]);
    assert!(decode_aseprite("b", &blend.build(), 4096).expect_err("blend").to_string().contains("`mult`"));

    let mut group_blend = AsepriteBuilder::new(2, 2, 32);
    group_blend.add_frame(100, vec![layer_chunk(&LayerSpec { layer_type: 1, blend_mode: 2, name: "screen_group", ..Default::default() })]);
    assert!(decode_aseprite("gb", &group_blend.build(), 4096).expect_err("group blend").to_string().contains("`screen_group`"));

    let mut group_opacity = AsepriteBuilder::new(2, 2, 32);
    group_opacity.add_frame(100, vec![layer_chunk(&LayerSpec { layer_type: 1, opacity: 128, name: "dim_group", ..Default::default() })]);
    assert!(decode_aseprite("go", &group_opacity.build(), 4096).expect_err("group opacity").to_string().contains("`dim_group`"));

    let mut z_cel = AsepriteBuilder::new(2, 2, 32);
    z_cel.add_frame(100, vec![layer_chunk(&LayerSpec::default()), image_cel_chunk(&ImageCelSpec {
        layer_index: 0, position_x: 0, position_y: 0, opacity: 255, z_index: 3, width: 2, height: 2, compressed: true, pixels: &[255u8; 16],
    })]);
    assert!(decode_aseprite("z", &z_cel.build(), 4096).expect_err("z index").to_string().contains("z-index"));

    let mut indexed_cel_opacity = AsepriteBuilder::new(2, 2, 8);
    indexed_cel_opacity.add_frame(100, vec![layer_chunk(&LayerSpec::default()), image_cel_chunk(&ImageCelSpec {
        layer_index: 0, position_x: 0, position_y: 0, opacity: 128, z_index: 0, width: 2, height: 2, compressed: false, pixels: &[1u8; 4],
    })]);
    assert!(decode_aseprite("io", &indexed_cel_opacity.build(), 4096).expect_err("indexed opacity").to_string().contains("indexed"));

    let mut late_palette = AsepriteBuilder::new(2, 2, 8);
    late_palette.add_frame(100, vec![layer_chunk(&LayerSpec::default())]);
    late_palette.add_frame(100, vec![palette_chunk(1, 0, &[(None, [10, 20, 30, 255])])]);
    assert!(decode_aseprite("lp", &late_palette.build(), 4096).expect_err("late palette").to_string().contains("frame 1"));

    let mut separate_group = AsepriteBuilder::new(2, 2, 32);
    separate_group.header_flags = 3;
    separate_group.add_frame(100, vec![layer_chunk(&LayerSpec { layer_type: 1, name: "sep_group", ..Default::default() })]);
    assert!(decode_aseprite("sg", &separate_group.build(), 4096).expect_err("sep group").to_string().contains("`sep_group`"));
}

#[test]
fn partial_and_named_palette_entries_index_accurately() {
    let mut builder = AsepriteBuilder::new(2, 1, 8);
    let partial = palette_chunk(20, 16, &[(Some("gold"), [212, 160, 48, 255]), (None, [99, 111, 122, 255])]);
    builder.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        partial,
        raw_cel(0, 2, 1, &[16, 17]),
    ]);
    let sheet = decode_aseprite("partial_pal.aseprite", &builder.build(), 4096).expect("partial palette");
    assert_eq!(&sheet.rgba[0..8], &[212, 160, 48, 255, 99, 111, 122, 255]);
}

#[test]
fn oversize_canvas_and_frame_counts_fail_before_allocation() {
    let mut big_canvas = AsepriteBuilder::new(5000, 5000, 32);
    big_canvas.add_frame(100, vec![]);
    assert!(matches!(decode_aseprite("c", &big_canvas.build(), 4096).expect_err("canvas"), AsepriteError::LimitExceeded { .. }));

    let builder = AsepriteBuilder::new(4, 4, 32);
    let big_frames = builder.build_with_magics(0xA5E0, 0xF1FA, 2000, false);
    assert!(matches!(decode_aseprite("f", &big_frames, 4096).expect_err("frames"), AsepriteError::LimitExceeded { .. }));

    let mut gpu_limit = AsepriteBuilder::new(32, 32, 32);
    gpu_limit.add_frame(100, vec![layer_chunk(&LayerSpec::default())]);
    gpu_limit.add_frame(100, vec![]);
    assert!(matches!(decode_aseprite("g", &gpu_limit.build(), 32).expect_err("gpu limit"), AsepriteError::LimitExceeded { .. }));

    let mut combined_budget = AsepriteBuilder::new(4096, 4096, 32);
    combined_budget.add_frame(100, vec![layer_chunk(&LayerSpec::default()), raw_cel(0, 1, 1, &[1, 2, 3, 255])]);
    assert!(matches!(decode_aseprite("cb", &combined_budget.build(), 4096).expect_err("combined budget"), AsepriteError::LimitExceeded { .. }));
}

#[test]
fn sheet_layouts_pack_into_up_to_four_columns_with_transparent_padding() {
    for (frame_count, expected_cols, expected_rows) in [(1usize, 1u32, 1u32), (3, 3, 1), (5, 4, 2)] {
        let mut builder = AsepriteBuilder::new(2, 2, 32);
        for frame_index in 0..frame_count {
            let color = [10 * (frame_index as u8 + 1), 20, 30, 255].repeat(4);
            let cel = raw_cel(0, 2, 2, &color);
            if frame_index == 0 {
                builder.add_frame(100, vec![layer_chunk(&LayerSpec::default()), cel]);
            } else {
                builder.add_frame(100, vec![cel]);
            }
        }
        let sheet = decode_aseprite("grid.aseprite", &builder.build(), 4096).expect("sheet grid");
        assert_eq!((sheet.grid.cols, sheet.grid.rows), (expected_cols, expected_rows));
        assert_eq!((sheet.width, sheet.height), (expected_cols * 2, expected_rows * 2));

        let last_frame = frame_count - 1;
        let pixel_x = (((last_frame as u32) % expected_cols) * 2) as usize;
        let pixel_y = (((last_frame as u32) / expected_cols) * 2) as usize;
        let offset = (pixel_y * sheet.width as usize + pixel_x) * 4;
        assert_eq!(&sheet.rgba[offset..offset + 4], &[10 * (frame_count as u8), 20, 30, 255]);

        if frame_count == 5 {
            let padding_offset = (2 * sheet.width as usize + 2) * 4;
            assert_eq!(&sheet.rgba[padding_offset..padding_offset + 4], &[0, 0, 0, 0]);
        }
    }
}

#[test]
fn a_sheet_too_tall_for_a_graphics_card_takes_more_columns() {
    // The exporter's own test holds these same numbers.
    assert_eq!(sheet_columns(28, 96), 4);
    assert_eq!(sheet_columns(256, 128), 4, "8192 tall, and no more");
    assert_eq!(sheet_columns(257, 128), 12);
    assert_eq!(sheet_columns(408, 112), 12);
    assert_eq!(sheet_columns(1, 9000), 4, "one cell cannot be made shorter");

    let layout = compute_sheet_layout("tall.aseprite", 112, 112, 408, 4096).expect("fits an older phone");
    assert_eq!((layout.columns, layout.width, layout.height), (12, 1344, 3808));
}

#[test]
fn zero_size_cel_and_metadata_count_limits_are_refused() {
    let mut zero_cel = AsepriteBuilder::new(2, 2, 32);
    zero_cel.add_frame(100, vec![layer_chunk(&LayerSpec::default()), raw_cel(0, 0, 0, &[])]);
    assert!(matches!(
        decode_aseprite("zero_cel.aseprite", &zero_cel.build(), 4096).expect_err("zero cel"),
        AsepriteError::InvalidFormat { .. }
    ));

    let mut too_many_layers = AsepriteBuilder::new(2, 2, 32);
    too_many_layers.add_frame(100, vec![layer_chunk(&LayerSpec::default()); MAX_LAYERS + 1]);
    assert!(matches!(
        decode_aseprite("layers.aseprite", &too_many_layers.build(), 4096).expect_err("layer limit"),
        AsepriteError::LimitExceeded { .. }
    ));

    let mut too_many_tags = AsepriteBuilder::new(2, 2, 32);
    let one_tag = vec![TagSpec { from_frame: 0, to_frame: 0, direction: 0, repeat: 0, name: "idle" }];
    too_many_tags.add_frame(100, vec![
        layer_chunk(&LayerSpec::default()),
        tags_chunk(&vec![TagSpec { from_frame: 0, to_frame: 0, direction: 0, repeat: 0, name: "idle" }; MAX_TAGS + 1]),
    ]);
    assert!(matches!(
        decode_aseprite("tags.aseprite", &too_many_tags.build(), 4096).expect_err("tag limit"),
        AsepriteError::LimitExceeded { .. }
    ));
    let _ = one_tag;

    let mut too_many_cels = AsepriteBuilder::new(1, 1, 32);
    let cel_chunks = vec![layer_chunk(&LayerSpec::default())]
        .into_iter()
        .chain((0..=MAX_TOTAL_CELS).map(|_| raw_cel(0, 1, 1, &[1, 2, 3, 255])))
        .collect();
    too_many_cels.add_frame(100, cel_chunks);
    assert!(matches!(
        decode_aseprite("cels.aseprite", &too_many_cels.build(), 4096).expect_err("cel limit"),
        AsepriteError::LimitExceeded { .. }
    ));

    let mut clip_budget = AsepriteBuilder::new(1, 1, 32);
    let span_tags: Vec<TagSpec<'_>> = vec![
        TagSpec { from_frame: 0, to_frame: (MAX_FRAMES - 1) as u16, direction: 0, repeat: 0, name: "idle" };
        65
    ];
    clip_budget.add_frame(100, vec![layer_chunk(&LayerSpec::default()), tags_chunk(&span_tags)]);
    for _ in 1..MAX_FRAMES {
        clip_budget.add_frame(100, vec![]);
    }
    assert!(matches!(
        decode_aseprite("clip_budget.aseprite", &clip_budget.build(), 4096).expect_err("clip frame limit"),
        AsepriteError::LimitExceeded { .. }
    ));
}

#[test]
fn indexed_palette_alpha_replaces_and_rgba_normal_blend_truncates_like_aseprite() {
    let mut indexed_builder = AsepriteBuilder::new(1, 1, 8);
    let palette = palette_chunk(3, 0, &[
        (None, [0, 0, 0, 0]),
        (None, [220, 40, 40, 255]),
        (None, [0, 0, 255, 128]),
    ]);
    indexed_builder.add_frame(100, vec![
        layer_chunk(&LayerSpec { name: "lower", ..Default::default() }),
        layer_chunk(&LayerSpec { name: "upper", ..Default::default() }),
        palette,
        raw_cel(0, 1, 1, &[1]),
        raw_cel(1, 1, 1, &[2]),
    ]);
    let indexed_sheet = decode_aseprite("palette_alpha.aseprite", &indexed_builder.build(), 4096).expect("indexed");
    assert_eq!(&indexed_sheet.rgba[0..4], &[0, 0, 255, 128]);

    let mut rgba_builder = AsepriteBuilder::new(2, 1, 32);
    rgba_builder.add_frame(100, vec![
        layer_chunk(&LayerSpec { name: "bottom", ..Default::default() }),
        layer_chunk(&LayerSpec { name: "top", ..Default::default() }),
        raw_cel(0, 2, 1, &[40, 80, 160, 255, 41, 81, 161, 255]),
        raw_cel(1, 2, 1, &[41, 81, 161, 128, 40, 80, 160, 128]),
    ]);
    let rgba_sheet = decode_aseprite("blend_trunc.aseprite", &rgba_builder.build(), 4096).expect("rgba blend");
    assert_eq!(&rgba_sheet.rgba[0..4], &[40, 80, 160, 255]);
    assert_eq!(&rgba_sheet.rgba[4..8], &[41, 81, 161, 255]);
}
