//! Parity oracle comparing decoded `.aseprite` masters against their exported PNG and `.sheet.ron` pairs.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use engine_core::aseprite::decode_aseprite;
use engine_core::prelude::TextureFilter;
use engine_core::sheet_file::parse_sheet_file;

const MAX_CHECK_TEXTURE_DIMENSION: u32 = 16_384;
const FPS_TOLERANCE: f32 = 1e-3;
const UV_TOLERANCE: f32 = 1e-6;

fn verify_pair(master_path: &Path, png_path: &Path, ron_path: &Path) -> Result<(), String> {
    let master_label = master_path.display().to_string();
    let master_bytes =
        fs::read(master_path).map_err(|error| format!("{master_label}: failed to read master: {error}"))?;
    let sheet = decode_aseprite(&master_label, &master_bytes, MAX_CHECK_TEXTURE_DIMENSION)
        .map_err(|error| error.to_string())?;

    let expected_image = image::open(png_path)
        .map_err(|error| format!("{}: failed to read PNG: {error}", png_path.display()))?
        .to_rgba8();
    let (expected_width, expected_height) = expected_image.dimensions();
    if sheet.width != expected_width || sheet.height != expected_height {
        return Err(format!(
            "{master_label}: decoded sheet is {}x{}, expected {expected_width}x{expected_height} from {}",
            sheet.width,
            sheet.height,
            png_path.display()
        ));
    }

    let expected_rgba = expected_image.into_raw();
    let cell_width = sheet.width / sheet.grid.cols;
    let cell_height = sheet.height / sheet.grid.rows;
    let total_pixels = (sheet.width as usize) * (sheet.height as usize);
    for pixel_index in 0..total_pixels {
        let offset = pixel_index * 4;
        let actual_pixel = &sheet.rgba[offset..offset + 4];
        let expected_pixel = &expected_rgba[offset..offset + 4];
        if actual_pixel[3] == 0 && expected_pixel[3] == 0 {
            continue;
        }
        if actual_pixel != expected_pixel {
            let sheet_x = (pixel_index as u32) % sheet.width;
            let sheet_y = (pixel_index as u32) / sheet.width;
            let cell_column = sheet_x / cell_width;
            let cell_row = sheet_y / cell_height;
            let cell_index = cell_row * sheet.grid.cols + cell_column;
            let local_x = sheet_x % cell_width;
            let local_y = sheet_y % cell_height;
            return Err(format!(
                "{master_label}: pixel mismatch at cell {cell_index} ({cell_column}, {cell_row}) pixel ({local_x}, {local_y}): expected {expected_pixel:?}, got {actual_pixel:?}"
            ));
        }
    }

    let ron_label = ron_path.display().to_string();
    let ron_text =
        fs::read_to_string(ron_path).map_err(|error| format!("{ron_label}: failed to read sidecar: {error}"))?;
    let parsed_sidecar = parse_sheet_file(&ron_label, &ron_text).map_err(|error| error.to_string())?;
    let (expected_grid, expected_clips, expected_filter) = parsed_sidecar
        .into_parts(&ron_label, expected_width, expected_height)
        .map_err(|error| error.to_string())?;

    if expected_filter != TextureFilter::Nearest {
        return Err(format!(
            "{master_label}: sidecar {ron_label} specifies filter {expected_filter:?}, expected Nearest"
        ));
    }

    if sheet.grid.cols != expected_grid.cols
        || sheet.grid.rows != expected_grid.rows
        || (sheet.grid.cell_uv_size().x - expected_grid.cell_uv_size().x).abs() > UV_TOLERANCE
        || (sheet.grid.cell_uv_size().y - expected_grid.cell_uv_size().y).abs() > UV_TOLERANCE
    {
        return Err(format!(
            "{master_label}: grid mismatch against {ron_label}: expected {:?}, got {:?}",
            expected_grid, sheet.grid
        ));
    }

    if sheet.clips.len() != expected_clips.len() {
        let first_extra = sheet
            .clips
            .get(expected_clips.len())
            .or_else(|| expected_clips.get(sheet.clips.len()))
            .map(|(name, _)| name.as_str())
            .unwrap_or("<none>");
        return Err(format!(
            "{master_label}: clip count {} differs from {} in {ron_label} (first unmatched clip '{first_extra}')",
            sheet.clips.len(),
            expected_clips.len()
        ));
    }

    for (clip_index, ((actual_name, actual_clip), (expected_name, expected_clip))) in
        sheet.clips.iter().zip(expected_clips.iter()).enumerate()
    {
        if actual_name != expected_name {
            return Err(format!(
                "{master_label}: clip {clip_index} name '{actual_name}' differs from '{expected_name}' in {ron_label}"
            ));
        }
        if actual_clip.frame_indices != expected_clip.frame_indices
            || actual_clip.looping != expected_clip.looping
            || (actual_clip.fps - expected_clip.fps).abs() > FPS_TOLERANCE
        {
            return Err(format!(
                "{master_label}: clip '{actual_name}' differs from {ron_label}: expected {expected_clip:?}, got {actual_clip:?}"
            ));
        }
    }

    Ok(())
}

fn sibling_paths(master_path: &Path) -> (PathBuf, PathBuf) {
    (
        master_path.with_extension("png"),
        master_path.with_extension("sheet.ron"),
    )
}

fn run(arguments: Vec<String>) -> Result<usize, String> {
    if arguments.is_empty() {
        return Err("usage: aseprite_check <master.aseprite>... | --pair <master> <png> <sheet.ron>".to_string());
    }

    if arguments.first().map(String::as_str) == Some("--pair") {
        if arguments.len() != 4 {
            return Err("usage: aseprite_check --pair <master> <png> <sheet.ron>".to_string());
        }
        verify_pair(
            Path::new(&arguments[1]),
            Path::new(&arguments[2]),
            Path::new(&arguments[3]),
        )?;
        return Ok(1);
    }

    let mut checked = 0usize;
    for path_argument in arguments {
        if path_argument == "--pair" {
            return Err("--pair must be the first argument and takes exactly three paths".to_string());
        }
        let master_path = PathBuf::from(path_argument);
        let (png_path, ron_path) = sibling_paths(&master_path);
        verify_pair(&master_path, &png_path, &ron_path)?;
        checked += 1;
    }
    Ok(checked)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(arguments) {
        Ok(checked) => {
            println!("aseprite_check: {checked} master(s) matched their PNG and .sheet.ron pair");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("aseprite_check FAIL: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/engine_core/fixtures/aseprite")
            .join(name)
    }

    #[test]
    fn two_layers_and_reference_fixtures_match_exported_pairs() {
        for stem in [
            "two_layers",
            "ref_indexed_background",
            "ref_indexed_palette_alpha",
            "ref_rgba_blend",
        ] {
            let master = fixture_path(&format!("{stem}.aseprite"));
            let (png, ron) = sibling_paths(&master);
            verify_pair(&master, &png, &ron).expect("fixture should match Aseprite export");
        }
        assert_eq!(
            sibling_paths(Path::new("sprites/hero.ase")),
            (
                PathBuf::from("sprites/hero.png"),
                PathBuf::from("sprites/hero.sheet.ron")
            )
        );
    }

    #[test]
    fn group_opacity_and_z_index_reference_fixtures_are_refused() {
        let group_bytes = fs::read(fixture_path("ref_group_opacity.aseprite")).expect("read fixture");
        let group_error = decode_aseprite("ref_group_opacity.aseprite", &group_bytes, 4096)
            .expect_err("group opacity < 255 must be refused");
        assert!(group_error.to_string().contains("faded_group"), "{group_error}");

        let z_bytes = fs::read(fixture_path("ref_z_index.aseprite")).expect("read fixture");
        let z_error = decode_aseprite("ref_z_index.aseprite", &z_bytes, 4096)
            .expect_err("nonzero cel z-index must be refused");
        assert!(z_error.to_string().contains("z-index"), "{z_error}");
    }

    #[test]
    fn linear_sidecar_filter_is_rejected() {
        let master = fixture_path("two_layers.aseprite");
        let (png, ron) = sibling_paths(&master);
        let original_ron = fs::read_to_string(&ron).expect("read sidecar");
        let linear_ron = original_ron.replace("filter: Nearest", "filter: Linear");
        assert_ne!(linear_ron, original_ron);

        let temporary_ron = std::env::temp_dir().join(format!(
            "aseprite_check_linear_{}_{}.sheet.ron",
            std::process::id(),
            0
        ));
        fs::write(&temporary_ron, linear_ron).expect("write temp sidecar");
        let result = verify_pair(&master, &png, &temporary_ron);
        let _ = fs::remove_file(&temporary_ron);

        let error = result.expect_err("linear sidecar filter must fail parity");
        assert!(error.contains("Linear") && error.contains("Nearest"), "{error}");
    }
}
