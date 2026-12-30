//! Offers to make Glissade the default player while it is not. Desktops let a program make that
//! choice, so it takes one click here, and never happens without it.
use crate::{AppWindow, memory};
use slint::ComponentHandle;
use std::{
    path::PathBuf,
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Who opens these with Glissade has made the choice. Rarer formats may well belong to another app.
const COMMON: [&str; 2] = ["video/mp4", "video/x-matroska"];
const ENTRY: &str = "glissade.desktop";
/// Two `xdg-mime` that write at the same time can lose the user's choices for all other files.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Everything that Glissade says it opens.
fn kinds() -> impl Iterator<Item = &'static str> {
    include_str!("../../packaging/linux/glissade.desktop")
        .lines()
        .find_map(|line| line.strip_prefix("MimeType="))
        .unwrap_or_default()
        .split(';')
        .filter(|kind| !kind.is_empty())
}

/// Desktops only know programs that are in their menu. An unpacked one is not.
fn is_in_menu() -> bool {
    let shared = std::env::var_os("XDG_DATA_DIRS")
        .filter(|folders| !folders.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let shared: Vec<PathBuf> = std::env::split_paths(&shared).collect();
    memory::xdg("XDG_DATA_HOME", ".local/share")
        .into_iter()
        .chain(shared)
        .any(|folder| folder.join("applications").join(ENTRY).exists())
}

/// `None` when there is nothing to ask.
fn is_default() -> Option<bool> {
    for kind in COMMON {
        let answer = Command::new("xdg-mime")
            .args(["query", "default", kind])
            .output()
            .ok()?;
        if String::from_utf8_lossy(&answer.stdout).trim() != ENTRY {
            return Some(false);
        }
    }
    Some(true)
}

/// Asking takes a moment, so the window does not wait for it.
fn show(ui: slint::Weak<AppWindow>) {
    std::thread::spawn(move || {
        let _turn = turn();
        let offer = is_in_menu() && is_default() == Some(false);
        let _ = ui.upgrade_in_event_loop(move |ui| {
            ui.set_offer_default_app(offer);
            ui.set_is_default_app(false);
        });
    });
}

/// The button stays and says so, or a second press would meet the row below it.
fn choose(ui: slint::Weak<AppWindow>) {
    std::thread::spawn(move || {
        let _turn = turn();
        let _ = Command::new("xdg-mime")
            .args(["default", ENTRY])
            .args(kinds())
            .status();
        let done = is_default() == Some(true);
        let _ = ui.upgrade_in_event_loop(move |ui| ui.set_is_default_app(done));
    });
}

fn turn() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn install_callbacks(ui: &AppWindow) {
    ui.set_sets_default_app(true);
    let weak = ui.as_weak();
    ui.on_check_default_app(move || show(weak.clone()));
    let weak = ui.as_weak();
    ui.on_open_default_apps(move || choose(weak.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_common_formats_are_among_those_it_opens() {
        assert!(
            COMMON
                .iter()
                .all(|common| kinds().any(|kind| kind == *common))
        );
        assert!(kinds().all(|kind| kind.starts_with("video/")));
    }
}
