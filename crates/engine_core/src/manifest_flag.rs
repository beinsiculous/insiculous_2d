//! The launch flags that write a file about a game and exit without opening it.

use std::ffi::OsString;
use std::path::PathBuf;

/// An export flag was given without a usable path — the export was asked for and cannot happen,
/// which must never fall through to opening the game. Holds the flag.
#[derive(Debug, thiserror::Error)]
#[error("{0} needs a file path")]
pub(crate) struct ManifestFlagError(pub(crate) &'static str);

/// The path after `flag` in `arguments`, in either form — `--flag <path>` or `--flag=<path>`:
/// `None` when the flag is absent, and an error when it is the last token, the next token starts
/// with `--`, or the `=` form is empty.
///
/// The space form refuses a value starting with `--` because that is how a forgotten path looks; a
/// path that really starts with `--` takes the `=` form. Arguments arrive as `OsString` so a
/// non-UTF-8 argument on a native launch is never a panic: the flag is matched through a lossy
/// view and the path after a space keeps its bytes.
pub(crate) fn path_after(
    flag: &'static str,
    mut arguments: impl Iterator<Item = OsString>,
) -> Result<Option<PathBuf>, ManifestFlagError> {
    while let Some(argument) = arguments.next() {
        let text = argument.to_string_lossy();
        let Some(rest) = text.strip_prefix(flag) else { continue };
        if rest.is_empty() {
            return match arguments.next() {
                Some(value) if !value.to_string_lossy().starts_with("--") => Ok(Some(PathBuf::from(value))),
                _ => Err(ManifestFlagError(flag)),
            };
        }
        match rest.strip_prefix('=') {
            Some("") => return Err(ManifestFlagError(flag)),
            Some(value) => return Ok(Some(PathBuf::from(value))),
            None => {}
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLAG: &str = "--achievements-manifest";

    fn path(arguments: &[&str]) -> Result<Option<PathBuf>, ManifestFlagError> {
        path_after(FLAG, arguments.iter().map(OsString::from))
    }

    #[test]
    fn the_path_is_read_after_a_space_or_an_equals_sign() {
        let expected = Some(PathBuf::from("out/a.json"));
        assert_eq!(path(&["--other", FLAG, "out/a.json", "tail"]).unwrap(), expected);
        assert_eq!(path(&["--achievements-manifest=out/a.json"]).unwrap(), expected);
    }

    #[test]
    fn no_flag_or_a_longer_flag_asks_for_no_export() {
        assert_eq!(path(&[]).unwrap(), None);
        assert_eq!(path(&["--other"]).unwrap(), None);
        assert_eq!(path(&["--achievements-manifest-old", "a.json"]).unwrap(), None);
    }

    #[test]
    fn a_flag_without_a_path_is_refused_by_name() {
        for arguments in [&[FLAG] as &[&str], &[FLAG, "--verbose"], &["--achievements-manifest="]] {
            assert_eq!(path(arguments).unwrap_err().to_string(), "--achievements-manifest needs a file path");
        }
    }
}
