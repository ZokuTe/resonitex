use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

/// Lexically normalize a path without touching the filesystem.
///
/// Absolute roots/prefixes are preserved and `..` stops at the root. The
/// destination containment checks in this crate therefore cannot be bypassed
/// with `.` / `..` segments.
pub fn clean_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Validate that a filename is a single normal path component.
pub(crate) fn validate_filename(filename: &str) -> Result<()> {
    if filename.is_empty() {
        return Err(Error::Path("artifact filename is empty".to_owned()));
    }
    if filename.contains(['/', '\\']) {
        return Err(Error::Path(format!(
            "artifact filename must not contain path separators: {filename}"
        )));
    }
    let mut components = Path::new(filename).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(Error::Path(format!(
            "artifact filename must be a single normal path component: {filename}"
        ))),
    }
}

/// Top-level directories under the Resonite install root that artifacts may
/// be installed into. These are the documented mod directories: `rml_mods`
/// (general mods), `rml_libs` (extra libraries), and `Libraries` (Plugins and
/// ResoniteModLoader). Matching is exact because the game directory layout is
/// case-sensitive on Linux; nested subdirectories below these roots are
/// allowed, but other top-level directories are not.
const PERMITTED_INSTALL_ROOTS: &[&str] = &["rml_mods", "rml_libs", "Libraries"];

/// Join a relative child location onto a base directory and verify the result
/// stays inside that base. Leading `/` is accepted because the Resonite mod
/// manifest convention writes install locations as `/rml_mods`, `/Libraries`.
///
/// The location must name at least one normal path component, its first
/// component must be one of `PERMITTED_INSTALL_ROOTS`, and traversal or
/// absolute components are rejected with [`Error::Path`].
pub fn destination_within(
    base: &Path,
    install_location: Option<&str>,
    filename: &str,
) -> Result<PathBuf> {
    if base.as_os_str().is_empty() {
        return Err(Error::NoResonitePath);
    }
    validate_filename(filename)?;
    let base_clean = clean_path(base);
    let raw_location = install_location.unwrap_or("rml_mods");
    let location = raw_location.trim_start_matches(['/', '\\']);
    let mut root: Option<&OsStr> = None;
    let mut dest = base_clean.clone();
    for component in Path::new(location).components() {
        match component {
            Component::Normal(part) => {
                if root.is_none() {
                    root = Some(part);
                }
                dest.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(Error::Path(format!(
                    "artifact install location escapes its directory: {raw_location:?}"
                )));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(Error::Path(format!(
                    "artifact install location is absolute: {raw_location:?}"
                )));
            }
        }
    }
    let Some(root) = root else {
        return Err(Error::Path(format!(
            "artifact install location must name a permitted mod directory: {raw_location:?}"
        )));
    };
    if !PERMITTED_INSTALL_ROOTS
        .iter()
        .any(|allowed| root == OsStr::new(allowed))
    {
        return Err(Error::Path(format!(
            "artifact install location must start with one of [{}]: {raw_location:?}",
            PERMITTED_INSTALL_ROOTS.join(", ")
        )));
    }
    dest.push(filename);
    let dest = clean_path(&dest);
    if !dest.starts_with(&base_clean) {
        return Err(Error::Path(format!(
            "artifact destination escapes the Resonite directory: {}",
            dest.display()
        )));
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_cannot_escape_base() {
        let base = Path::new("/tmp/resonite");
        let dest = destination_within(base, Some("/rml_mods"), "Foo.dll").unwrap();
        assert_eq!(dest, PathBuf::from("/tmp/resonite/rml_mods/Foo.dll"));
        assert!(destination_within(base, Some("/../escape"), "Foo.dll").is_err());
        assert!(destination_within(base, Some("/Libraries"), "../../etc/passwd").is_err());
    }

    #[test]
    fn leading_slash_install_location_is_relative() {
        let dest =
            destination_within(Path::new("/tmp/resonite"), Some("/Libraries"), "RML.dll").unwrap();
        assert_eq!(dest, PathBuf::from("/tmp/resonite/Libraries/RML.dll"));
    }

    #[test]
    fn traversal_filenames_and_locations_are_rejected() {
        let base = Path::new("/tmp/resonite");
        for filename in [
            "",
            ".",
            "..",
            "../escape.dll",
            "sub/escape.dll",
            "sub\\escape.dll",
            "/escape.dll",
        ] {
            assert!(
                destination_within(base, Some("/rml_mods"), filename).is_err(),
                "expected filename {filename:?} to be rejected"
            );
        }
        for location in ["/../escape", "rml_mods/../../escape", "..", "a/../b"] {
            assert!(
                destination_within(base, Some(location), "Foo.dll").is_err(),
                "expected location {location:?} to be rejected"
            );
        }
    }

    #[test]
    fn valid_filenames_and_subdirectories_are_accepted() {
        let base = Path::new("/tmp/resonite");
        for filename in ["Foo.dll", "Foo.dll.disabled", ".hidden", "Foo..dll"] {
            validate_filename(filename).unwrap();
            assert_eq!(
                destination_within(base, Some("/Libraries"), filename).unwrap(),
                PathBuf::from("/tmp/resonite/Libraries").join(filename)
            );
        }
        assert_eq!(
            destination_within(base, Some("rml_mods/sub"), "Foo.dll").unwrap(),
            PathBuf::from("/tmp/resonite/rml_mods/sub/Foo.dll")
        );
        assert_eq!(
            destination_within(base, Some("./rml_mods/./"), "Foo.dll").unwrap(),
            PathBuf::from("/tmp/resonite/rml_mods/Foo.dll")
        );
    }

    #[test]
    fn permitted_install_roots_are_accepted() {
        let base = Path::new("/tmp/resonite");
        let cases = [
            (None, "/tmp/resonite/rml_mods/Foo.dll"),
            (Some("/rml_mods"), "/tmp/resonite/rml_mods/Foo.dll"),
            (Some("rml_mods"), "/tmp/resonite/rml_mods/Foo.dll"),
            (Some("rml_libs"), "/tmp/resonite/rml_libs/Foo.dll"),
            (Some("/rml_libs"), "/tmp/resonite/rml_libs/Foo.dll"),
            (Some("rml_libs/Sub"), "/tmp/resonite/rml_libs/Sub/Foo.dll"),
            (Some("/Libraries"), "/tmp/resonite/Libraries/Foo.dll"),
            (Some("Libraries"), "/tmp/resonite/Libraries/Foo.dll"),
            (
                Some("/Libraries/Sub/Deep"),
                "/tmp/resonite/Libraries/Sub/Deep/Foo.dll",
            ),
            (
                Some("/./Libraries/Sub"),
                "/tmp/resonite/Libraries/Sub/Foo.dll",
            ),
        ];
        for (location, expected) in cases {
            assert_eq!(
                destination_within(base, location, "Foo.dll").unwrap(),
                PathBuf::from(expected),
                "location {location:?}"
            );
        }
    }

    #[test]
    fn empty_and_disallowed_install_roots_are_rejected() {
        let base = Path::new("/tmp/resonite");
        for location in [
            "",
            "/",
            "//",
            ".",
            "./",
            "/./",
            "Root",
            "/Root",
            "Resonite_Data",
            "/Resonite_Data",
            "Resonite_Data/sub",
            "libraries",
            "rml_mods/..",
            "rml_mods/../rml_libs",
            "Libraries/..",
            "Libraries/../Resonite_Data",
        ] {
            let error = destination_within(base, Some(location), "Foo.dll")
                .expect_err(&format!("expected location {location:?} to be rejected"));
            match error {
                Error::Path(message) => {
                    assert!(
                        message.contains(&format!("{location:?}")),
                        "error for {location:?} should include the location: {message}"
                    );
                }
                other => panic!("expected Error::Path for {location:?}, got {other:?}"),
            }
        }
    }

    #[test]
    fn destination_matches_cleaned_base_location_and_filename() {
        let base = Path::new("/tmp/./resonite/../resonite/");
        let location = Some("/rml_mods/./nested");
        let filename = "Foo.dll";
        let dest = destination_within(base, location, filename).unwrap();
        let expected = clean_path(base).join(clean_path(Path::new("rml_mods/nested")));
        assert_eq!(dest, expected.join(filename));
    }
}
