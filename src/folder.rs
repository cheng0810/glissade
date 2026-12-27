//! The videos beside the one that plays, in File Explorer's order: `2` precedes `10`.
use crate::{VIDEOS, has_extension};
use std::{
    cmp::Ordering,
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};

#[link(name = "shlwapi")]
unsafe extern "system" {
    fn StrCmpLogicalW(first: *const u16, second: *const u16) -> i32;
}

fn compare(first: &OsStr, second: &OsStr) -> Ordering {
    let wide = |text: &OsStr| text.encode_wide().chain([0]).collect::<Vec<_>>();
    let (first, second) = (wide(first), wide(second));
    // SAFETY: both strings end with NUL and outlive the call.
    unsafe { StrCmpLogicalW(first.as_ptr(), second.as_ptr()) }.cmp(&0)
}

/// Includes the video itself, whatever its extension. May wait for a slow drive.
pub fn videos_beside(video: &Path) -> Vec<PathBuf> {
    let entries = video.parent().and_then(|folder| folder.read_dir().ok());
    let mut names: Vec<_> = entries
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| {
            has_extension(Path::new(name), &VIDEOS) || Some(&**name) == video.file_name()
        })
        .collect();
    names.sort_by(|first, second| compare(first, second));
    names
        .into_iter()
        .map(|name| video.with_file_name(name))
        .collect()
}

/// The place of a file in the list, however its letters are written.
pub fn place(files: &[PathBuf], file: &str) -> Option<usize> {
    files
        .iter()
        .position(|other| other.to_string_lossy().eq_ignore_ascii_case(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_ordered_by_value() {
        let folder = std::env::temp_dir().join(format!("glide-folder-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["第 10 話.mkv", "第 2 話.MP4", "第 2 話.srt", "第 1 話.mkv"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let files = videos_beside(&folder.join("第 1 話.mkv"));
        std::fs::remove_dir_all(&folder).unwrap();
        let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap()).collect();
        assert_eq!(names, ["第 1 話.mkv", "第 2 話.MP4", "第 10 話.mkv"]);
        assert_eq!(
            place(&files, &files[1].to_string_lossy().to_lowercase()),
            Some(1)
        );
    }
}
