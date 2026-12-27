//! What plays one after another: the videos of the folder, or the list the user has arranged,
//! which `playlist.txt` keeps.
use crate::{
    AppWindow, FilmRow, Player, VIDEOS, clock, folder, has_extension,
    lang::{say, tr},
    memory, name_end,
    preview::{Key, Request},
    refill,
};
use slint::{ComponentHandle, Image};
use std::{collections::VecDeque, path::PathBuf};

/// The room for a picture, as in `ui/film-list.slint`.
const ROOM: (f64, f64) = (84., 47.);
/// More rows than any screen shows below the first one.
const IN_VIEW: usize = 24;
const KEPT_PICTURES: usize = 300;

fn file() -> Option<PathBuf> {
    Some(memory::folder()?.join("playlist.txt"))
}

fn read() -> Vec<PathBuf> {
    let text = file().and_then(|file| std::fs::read_to_string(file).ok());
    let text = text.unwrap_or_default();
    text.lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn write(files: &[PathBuf]) {
    let Some(file) = file() else { return };
    if files.is_empty() {
        let _ = std::fs::remove_file(file);
        return;
    }
    let lines = files.iter().map(|path| path.to_string_lossy() + "\n");
    let part = file.with_extension("new");
    let _ = file.parent().map(std::fs::create_dir_all);
    if std::fs::write(&part, lines.collect::<String>()).is_ok() {
        let _ = std::fs::rename(part, file);
    }
}

/// The list that was arranged, if the film is on it. May wait for a slow drive.
pub fn arranged(film: &str) -> Option<Vec<PathBuf>> {
    let mut files = read();
    folder::place(&files, film)?;
    files.retain(|path| path.is_file());
    Some(files)
}

/// Moves one entry to the place of another.
fn move_entry<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from == to || from >= list.len() || to >= list.len() {
        return false;
    }
    let entry = list.remove(from);
    list.insert(to, entry);
    true
}

/// How long everything takes, once that is known of every film.
fn total(count: usize, lengths: &[f64]) -> String {
    let films = say!("{count} 部", "{count} videos");
    let minutes = (lengths.iter().sum::<f64>() / 60.).round() as u64;
    if lengths.len() < count || minutes == 0 {
        return films;
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    if hours == 0 {
        say!("{films} · {rest} 分", "{films} · {rest} min")
    } else {
        say!(
            "{films} · {hours} 小時 {rest} 分",
            "{films} · {hours} h {rest} min"
        )
    }
}

impl Player {
    /// Fills the list. What takes time follows.
    pub fn show_list(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let files = self.files.borrow();
        let current = folder::place(&files, &self.path.borrow());
        ui.set_list_now(current.map_or(-1, |place| place as i32));
        ui.set_list_own(self.own_list.get());
        let memory = self.memory.borrow();
        let found = self.list_pictures.borrow();
        let mut lengths = Vec::new();
        let rows = files.iter().enumerate().map(|(index, path)| {
            let text = path.to_string_lossy();
            let (position, known, seen) = memory.progress(&text);
            let (picture, length) = found.get(path).cloned().unwrap_or_default();
            let length = [self.duration.get(), length, known]
                .into_iter()
                .skip(usize::from(current != Some(index)))
                .find(|length| *length > 0.);
            lengths.extend(length);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let end = name_end(&name);
            FilmRow {
                name: name.as_ref().into(),
                start: name[..name.len() - end.len()].into(),
                end: end.into(),
                length: length.map(clock).unwrap_or_default().into(),
                picture,
                part: if known > 0. {
                    (position / known) as f32
                } else {
                    0.
                },
                seen,
            }
        });
        let rows: Vec<_> = rows.collect();
        ui.set_list_text(total(rows.len(), &lengths).into());
        ui.set_list_rows(refill(ui.get_list_rows(), rows));
        drop((files, memory, found));
        self.want_list_pictures(&ui);
    }

    /// Asks for the pictures of the rows in view that have none yet.
    pub fn want_list_pictures(&self, ui: &AppWindow) {
        if !ui.get_list_open() || ui.get_menu() == 4 {
            return;
        }
        let scale = f64::from(ui.window().scale_factor());
        let found = self.list_pictures.borrow();
        let files = self.files.borrow();
        let top = ui.get_list_top().max(0) as usize;
        let missing = files.iter().skip(top).take(IN_VIEW);
        let missing = missing.filter(|path| !found.contains_key(*path));
        let requests: VecDeque<_> = missing
            .map(|path| Request {
                path: path.to_string_lossy().into_owned(),
                time: 0.,
                width: (ROOM.0 * scale) as u32,
                height: (ROOM.1 * scale) as u32,
                turn: 0,
                exact: false,
                key: Key::Film(path.clone()),
            })
            .collect();
        if let Some(previews) = &mut *self.previews.borrow_mut() {
            previews.later(requests);
        }
    }

    pub fn list_picture_ready(&self, path: PathBuf, picture: Image, length: f64) {
        let mut found = self.list_pictures.borrow_mut();
        if found.len() >= KEPT_PICTURES {
            found.clear();
        }
        found.insert(path, (picture, length));
        drop(found);
        // The rest is on its way already, so this asks for nothing new.
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.get_list_open() {
            self.show_list();
        }
    }

    /// From now on this is a list of its own, which stays when Glissade is closed.
    fn arrange(&self, change: impl FnOnce(&mut Vec<PathBuf>) -> bool) {
        if change(&mut self.files.borrow_mut()) {
            self.own_list.set(true);
            write(&self.files.borrow());
            self.list_changed();
        }
    }

    pub fn list_changed(&self) {
        self.show_neighbors();
        self.show_list();
    }

    pub fn add_films(&self, paths: &[PathBuf]) {
        self.arrange(|files| {
            let before = files.len();
            for path in paths {
                let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
                let new = folder::place(files, &path.to_string_lossy()).is_none();
                if new && has_extension(&path, &VIDEOS) {
                    files.push(path);
                }
            }
            files.len() > before
        });
    }

    /// Back to the videos of the folder. The arranged list is forgotten.
    fn use_folder(&self) {
        write(&[]);
        self.own_list.set(false);
        let (path, number) = (PathBuf::from(&*self.path.borrow()), self.file.get());
        std::thread::spawn(move || {
            let files = folder::videos_beside(&path);
            let _ = slint::invoke_from_event_loop(move || {
                crate::with_player(|player| {
                    if player.file.get() == number && !player.own_list.get() {
                        player.files.replace(files);
                        player.list_changed();
                    }
                });
            });
        });
    }
}

pub fn install(ui: &AppWindow, player: &std::rc::Rc<Player>) {
    let own = player.clone();
    ui.on_look_at_list(move || own.show_list());
    let own = player.clone();
    ui.on_want_list_pictures(move || {
        if let Some(ui) = own.ui.upgrade() {
            own.want_list_pictures(&ui);
        }
    });
    let own = player.clone();
    ui.on_play_film(move |index| {
        let path = own.files.borrow().get(index as usize).cloned();
        let current = own
            .ui
            .upgrade()
            .is_some_and(|ui| ui.get_list_now() == index);
        if let Some(path) = path.filter(|_| !current) {
            own.open(&path);
        }
    });
    let own = player.clone();
    ui.on_move_film(move |from, to| {
        own.arrange(|files| move_entry(files, from as usize, to as usize));
    });
    let own = player.clone();
    ui.on_remove_film(move |index| {
        own.arrange(|files| {
            let there = (index as usize) < files.len();
            if there {
                files.remove(index as usize);
            }
            there
        });
    });
    let own = player.clone();
    ui.on_use_folder(move || own.use_folder());
    let weak = ui.as_weak();
    ui.on_add_films(move || {
        let Some(ui) = weak.upgrade() else { return };
        let dialog = rfd::FileDialog::new()
            .add_filter(tr("影片", "Videos"), &VIDEOS)
            .add_filter(tr("所有檔案", "All files"), &["*"]);
        crate::choose(&ui, dialog, rfd::FileDialog::pick_files, |player, paths| {
            player.add_films(&paths);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_move_to_the_place_of_another() {
        let moved = |from, to| {
            let mut list = vec!['a', 'b', 'c', 'd'];
            let changed = move_entry(&mut list, from, to);
            (changed, list.iter().collect::<String>())
        };
        assert_eq!(moved(0, 2), (true, "bcad".into()));
        assert_eq!(moved(3, 0), (true, "dabc".into()));
        assert_eq!(moved(1, 1), (false, "abcd".into()));
        assert_eq!(moved(1, 4), (false, "abcd".into()));
    }

    #[test]
    fn the_total_waits_for_every_length() {
        assert!(!total(3, &[60., 60.]).contains('·'));
        assert!(total(2, &[3600., 1800.]).contains("30"));
    }
}
