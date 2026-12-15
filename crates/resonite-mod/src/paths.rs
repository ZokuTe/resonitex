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

/// Join a relative child location onto a base directory and verify the result
/// stays inside that base. Leading `/` is accepted because the Resonite mod
/// manifest convention writes install locations as `/rml_mods`, `/Libraries`.
pub fn destination_within(
    base: &Path,
    install_location: Option<&str>,
    filename: &str,
) -> Result<PathBuf> {
    if base.as_os_str().is_empty() {
        return Err(Error::NoResonitePath);
    }
    let base_clean = clean_path(base);
    let location = install_location.unwrap_or("rml_mods");
    let location = location.trim_start_matches(['/', '\\']);
    let location_path = Path::new(location);
    if location_path
        .components()
        .any(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
    {
        return Err(Error::Path(format!(
            "artifact install location is absolute: {location}"
        )));
    }
    if filename.is_empty() {
        return Err(Error::Path("artifact filename is empty".to_owned()));
    }
    let mut dest = base_clean.join(location_path);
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
}
