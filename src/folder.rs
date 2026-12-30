//! The videos beside the one that plays, in File Explorer's order: `2` precedes `10`.
use crate::{SUBTITLES, VIDEOS, has_extension};
use std::{
    cmp::Ordering,
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[cfg(windows)]
#[link(name = "shlwapi")]
unsafe extern "system" {
    fn StrCmpLogicalW(first: *const u16, second: *const u16) -> i32;
}

#[cfg(windows)]
fn compare(first: &OsStr, second: &OsStr) -> Ordering {
    use std::os::windows::ffi::OsStrExt;
    let wide = |text: &OsStr| text.encode_wide().chain([0]).collect::<Vec<_>>();
    let (first, second) = (wide(first), wide(second));
    // SAFETY: both strings end with NUL and outlive the call.
    unsafe { StrCmpLogicalW(first.as_ptr(), second.as_ptr()) }.cmp(&0)
}

/// Numbers by their value, and letters whatever their case.
#[cfg(not(windows))]
fn compare(first: &OsStr, second: &OsStr) -> Ordering {
    let (first, second) = (first.to_string_lossy(), second.to_string_lossy());
    let (mut a, mut b) = (&*first, &*second);
    loop {
        let (Some(one), Some(other)) = (a.chars().next(), b.chars().next()) else {
            // Names that differ only in case or zeros still have an order.
            return a.len().cmp(&b.len()).then_with(|| first.cmp(&second));
        };
        let order = if one.is_ascii_digit() && other.is_ascii_digit() {
            let (x, y) = (number(&mut a), number(&mut b));
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            (a, b) = (&a[one.len_utf8()..], &b[other.len_utf8()..]);
            one.to_lowercase().cmp(other.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Takes the digits off the start, and returns them without zeros in front.
#[cfg(not(windows))]
fn number<'a>(text: &mut &'a str) -> &'a str {
    let end = text.bytes().take_while(u8::is_ascii_digit).count();
    let (digits, rest) = text.split_at(end);
    *text = rest;
    digits.trim_start_matches('0')
}

/// Where subtitles often are, beside the film. mpv for Windows takes the list as it is.
pub const SUBTITLE_FOLDERS: &str = "Subs;Sub;Subtitles;字幕";

/// Those that this film has, as they are spelled there.
fn subtitle_folders(video: &Path) -> Vec<String> {
    let known = SUBTITLE_FOLDERS.split(';').map(str::to_owned);
    if cfg!(windows) {
        return known.collect();
    }
    let Some(folder) = video.parent() else {
        return Vec::new();
    };
    // Some drives do not care about case, so only one spelling of each counts.
    known
        .filter_map(|name| {
            let spelled = [name.to_lowercase(), name.to_uppercase()];
            [name]
                .into_iter()
                .chain(spelled)
                .find(|name| folder.join(name).is_dir())
        })
        .collect()
}

/// The same for mpv, which separates them as the system does.
#[cfg(not(windows))]
pub fn subtitle_paths(video: &Path) -> String {
    subtitle_folders(video).join(":")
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

/// The subtitles in folders beside a film that are not named like it. mpv loads the others.
/// Only for the single film of a folder, because otherwise they may belong to another one.
pub fn other_subtitles(video: &Path) -> Vec<PathBuf> {
    let lower = |path: &Path| {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
    };
    let (Some(folder), Some(film)) = (video.parent(), lower(video)) else {
        return Vec::new();
    };
    let mut files: Vec<_> = subtitle_folders(video)
        .into_iter()
        .filter_map(|name| folder.join(name).read_dir().ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|file| has_extension(file, &SUBTITLES))
        .filter(|file| lower(file).is_some_and(|name| !name.contains(&film)))
        // The pictures of an `idx` file, which loads them itself.
        .filter(|file| !has_extension(file, &["sub"]) || !file.with_extension("idx").exists())
        .collect();
    files.sort_by(|first, second| compare(first.as_os_str(), second.as_os_str()));
    files
}

/// Whether two paths are of one file. Only Windows does not care about the case of letters.
pub fn same(first: &str, second: &str) -> bool {
    if cfg!(windows) {
        first.eq_ignore_ascii_case(second)
    } else {
        first == second
    }
}

/// The place of a file in the list.
pub fn place(files: &[PathBuf], file: &str) -> Option<usize> {
    files
        .iter()
        .position(|other| same(&other.to_string_lossy(), file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_ordered_by_value() {
        let folder = std::env::temp_dir().join(format!("glissade-folder-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["第 10 話.mkv", "第 2 話.MP4", "第 2 話.srt", "第 1 話.mkv"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let files = videos_beside(&folder.join("第 1 話.mkv"));
        std::fs::remove_dir_all(&folder).unwrap();
        let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap()).collect();
        assert_eq!(names, ["第 1 話.mkv", "第 2 話.MP4", "第 10 話.mkv"]);
        let lower = files[1].to_string_lossy().to_lowercase();
        assert_eq!(place(&files, &lower), cfg!(windows).then_some(1));
        assert_eq!(place(&files, &files[1].to_string_lossy()), Some(1));
    }

    #[cfg(not(windows))]
    #[test]
    fn folders_of_subtitles_count_in_any_case() {
        let folder = std::env::temp_dir().join(format!("glissade-subs-{}", std::process::id()));
        for name in ["subs", "SUB", "Subtitles", "subtitles", "字幕", "other"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("subs/2_English.srt"), "").unwrap();
        let film = folder.join("film.mkv");
        let (paths, files) = (subtitle_paths(&film), other_subtitles(&film));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(paths, "subs:SUB:Subtitles:字幕");
        assert_eq!(files, [folder.join("subs/2_English.srt")]);
        assert_eq!(subtitle_paths(&film), "");
    }
}
