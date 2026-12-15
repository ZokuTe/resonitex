use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Icons are compiled in; the app ships as a single binary.
pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        fn load_icon(path: &str) -> Option<&'static [u8]> {
            match path {
                $(concat!("icons/", $name, ".svg") => Some(include_bytes!(concat!("../assets/icons/", $name, ".svg"))),)*
                _ => None,
            }
        }
    };
}

icons!(
    "activity",
    "alert",
    "arrow-up",
    "chat",
    "check",
    "compass",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "copy",
    "download",
    "edit",
    "external",
    "eye",
    "file",
    "folder",
    "folder-plus",
    "grid",
    "home",
    "image",
    "inbox",
    "link",
    "list",
    "logout",
    "more",
    "music",
    "note",
    "package",
    "paperclip",
    "mic",
    "panel",
    "pause",
    "play",
    "pin",
    "plus",
    "refresh",
    "search",
    "send",
    "server",
    "stop",
    "settings",
    "tag",
    "trash",
    "upload",
    "user-plus",
    "users",
    "world",
    "x",
);

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(load_icon(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        if path.is_empty() || path == "icons" {
            Ok(vec!["icons".into()])
        } else {
            Ok(vec![])
        }
    }
}
