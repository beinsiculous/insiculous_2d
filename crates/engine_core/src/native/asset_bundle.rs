//! Unpacking the assets an Android package carries.
//!
//! The engine reads assets by path, whole directories included, and a package's assets are
//! no files. So the first start of a build copies them out, to a directory named after their
//! contents: a start of the same build finds it and copies nothing, and an update's copy
//! never mixes with the one it replaces.

use std::io;
use std::path::{Component, Path, PathBuf};

/// Where a copy is made; it takes its own name once it is whole.
const UNFINISHED: &str = "unfinished";

fn invalid(reason: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

/// `path` as listed, if it stays inside the directory it is joined to.
fn inside(path: &str) -> io::Result<&Path> {
    let path = Path::new(path);
    let plain = path.components().all(|part| matches!(part, Component::Normal(_)));
    if plain && path.components().next().is_some() {
        Ok(path)
    } else {
        Err(invalid(format!("the asset path {path:?} leaves the bundle")))
    }
}

/// The directory in `unpacked` with every asset `list` names — the contents' own name on its
/// first line, then a line for each file with its size in bytes and its path — copied there through `read` if
/// this build has not done it yet. Copies other builds left are removed. An error leaves
/// nothing that a later start would take for whole.
pub(super) fn unpack(list: &str, unpacked: &Path, read: impl Fn(&str) -> io::Result<Vec<u8>>) -> io::Result<PathBuf> {
    let mut lines = list.lines();
    let name = inside(lines.next().unwrap_or_default())?;
    let directory = unpacked.join(name);
    if directory.is_dir() {
        return Ok(directory);
    }
    if unpacked.is_dir() {
        std::fs::remove_dir_all(unpacked)?;
    }
    let unfinished = unpacked.join(UNFINISHED);
    for line in lines {
        let (size, path) = line.split_once(' ').ok_or_else(|| invalid(format!("not an asset: {line:?}")))?;
        let bytes = read(path)?;
        if size.parse() != Ok(bytes.len()) {
            return Err(invalid(format!("{path:?} has {} bytes, not {size}", bytes.len())));
        }
        let file = unfinished.join(inside(path)?);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, bytes)?;
    }
    std::fs::rename(unfinished, &directory)?;
    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = "build-one\n4 sprites/frank.png\n3 fonts/font.ttf\n";

    fn package(path: &str) -> io::Result<Vec<u8>> {
        match path {
            "sprites/frank.png" => Ok(b"bark".to_vec()),
            "fonts/font.ttf" => Ok(b"abc".to_vec()),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }

    #[test]
    fn a_build_is_unpacked_once_and_an_update_replaces_it() {
        let home = tempfile::tempdir().expect("a directory");
        let unpacked = home.path().join("assets");
        let first = unpack(LISTED, &unpacked, package).expect("unpacks");
        assert_eq!(std::fs::read(first.join("sprites/frank.png")).expect("reads"), b"bark");
        assert_eq!(std::fs::read(first.join("fonts/font.ttf")).expect("reads"), b"abc");

        let again = unpack(LISTED, &unpacked, |path| panic!("{path} is there already"));
        assert_eq!(again.expect("finds it"), first);

        let second = unpack("build-two\n3 fonts/font.ttf\n", &unpacked, package).expect("unpacks");
        assert!(second.join("fonts/font.ttf").is_file());
        assert!(!first.exists(), "the old build's copy is gone");
    }

    #[test]
    fn a_copy_cut_short_is_made_again() {
        let home = tempfile::tempdir().expect("a directory");
        let unpacked = home.path().join("assets");
        let cut_short = |path: &str| if path.starts_with("fonts") { Err(io::ErrorKind::Other.into()) } else { package(path) };
        assert!(unpack(LISTED, &unpacked, cut_short).is_err());
        assert!(unpack(LISTED, &unpacked, |_| Ok(b"four".to_vec())).is_err(), "a file of the wrong size is refused");
        let whole = unpack(LISTED, &unpacked, package).expect("unpacks");
        assert_eq!(std::fs::read(whole.join("sprites/frank.png")).expect("reads"), b"bark");
    }

    #[test]
    fn a_list_cannot_write_outside_its_own_directory() {
        let home = tempfile::tempdir().expect("a directory");
        for list in ["", "../build\n", "/build\n", "build\n4 ../sprites/frank.png\n", "build\n4 /etc/frank.png\n"] {
            assert!(unpack(list, &home.path().join("assets"), |_| Ok(b"bark".to_vec())).is_err(), "{list:?}");
        }
        assert!(!home.path().join("sprites").exists());
    }
}
