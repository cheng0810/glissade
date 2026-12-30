//! Where screenshots go: a folder of Glissade's own among the user's pictures.
use std::path::{Path, PathBuf};

/// The folder that `user-dirs.dirs` names, which desktops write in the user's language.
fn named(text: &str, home: &Path) -> Option<PathBuf> {
    let value = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("XDG_PICTURES_DIR="))?
        .trim_matches('"');
    match value.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => Some(PathBuf::from(value)).filter(|folder| folder.is_absolute()),
    }
}

pub fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("GLISSADE_DATA") {
        return Some(PathBuf::from(folder).join("pictures"));
    }
    let home = std::env::home_dir()?;
    let config = crate::memory::xdg("XDG_CONFIG_HOME", ".config")?;
    let pictures = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| named(&text, &home))
        .unwrap_or_else(|| home.join("Pictures"));
    Some(pictures.join("Glissade"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_names_the_folder() {
        let home = Path::new("/home/a");
        let named = |text| named(text, home);
        let text = "# Comment\nXDG_MUSIC_DIR=\"$HOME/音樂\"\nXDG_PICTURES_DIR=\"$HOME/圖片\"\n";
        assert_eq!(named(text), Some("/home/a/圖片".into()));
        assert_eq!(
            named("XDG_PICTURES_DIR=\"/data/p\""),
            Some("/data/p".into())
        );
        assert_eq!(named("XDG_PICTURES_DIR=\"p\""), None);
        assert_eq!(named(""), None);
    }
}
