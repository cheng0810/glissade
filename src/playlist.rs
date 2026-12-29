//! What plays one after another: the videos of the folder, or the list the user has arranged,
//! which `playlist.txt` keeps.
use crate::{
    AppWindow, FilmRow, Player, VIDEOS, clock, folder, has_extension,
    lang::{say, tr},
    memory, name_end,
    preview::{Key, Request},
    refill,
};
use slint::{ComponentHandle, Image, Model};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
};

/// The room for a picture, as in `ui/film-list.slint`.
const ROOM: (f64, f64) = (84., 47.);
/// The height of a row with the space below it, as there.
const ROW: f32 = 63.;
/// More rows than most screens show below the first one, so that some are ready for scrolling.
const IN_VIEW: usize = 24;
const KEPT_PICTURES: usize = 300;

/// The latest pictures of the list. The one that was not in view for longest leaves first.
#[derive(Default)]
pub struct Pictures<T = Image> {
    kept: HashMap<PathBuf, (T, u64)>,
    uses: u64,
}

impl<T: Clone> Pictures<T> {
    fn get(&self, film: &Path) -> Option<T> {
        self.kept.get(film).map(|(picture, _)| picture.clone())
    }

    /// Whether there is one, which is in use now.
    fn uses(&mut self, film: &Path) -> bool {
        self.uses += 1;
        let entry = self.kept.get_mut(film);
        entry.map(|entry| entry.1 = self.uses).is_some()
    }

    /// Returns the film whose picture had to leave for this one.
    fn insert(&mut self, film: PathBuf, picture: T) -> Option<PathBuf> {
        let mut gone = None;
        if self.kept.len() >= KEPT_PICTURES && !self.kept.contains_key(&film) {
            let oldest = self.kept.iter().min_by_key(|(_, (_, used))| *used);
            gone = oldest.map(|(film, _)| film.clone());
            gone.as_ref().map(|film| self.kept.remove(film));
        }
        self.uses += 1;
        self.kept.insert(film, (picture, self.uses));
        gone
    }
}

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

/// How long everything takes, once that is known of every film. A length of 0 is not.
fn total(lengths: &[f64]) -> String {
    let count = lengths.len();
    let films = say!("{count} 部", "{count} videos");
    let minutes = (lengths.iter().sum::<f64>() / 60.).round() as u64;
    if lengths.contains(&0.) || minutes == 0 {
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
        let current = self.show_place(&ui);
        let files = self.files.borrow();
        let rows = files.iter().enumerate();
        let rows = rows.map(|(index, path)| self.film_row(path, current == Some(index)));
        let (rows, lengths): (Vec<_>, Vec<_>) = rows.unzip();
        ui.set_list_text(total(&lengths).into());
        self.list_lengths.replace(lengths);
        ui.set_list_rows(refill(ui.get_list_rows(), rows));
        drop(files);
        self.want_list_pictures(&ui);
    }

    /// Tells which film of the list plays, and whose list it is.
    fn show_place(&self, ui: &AppWindow) -> Option<usize> {
        let current = folder::place(&self.files.borrow(), &self.path.borrow());
        ui.set_list_now(current.map_or(-1, |place| place as i32));
        ui.set_list_own(self.own_list.get());
        ui.set_list_many(self.files.borrow().len() > 1);
        current
    }

    /// What the list shows of a film, and its length or 0.
    fn film_row(&self, path: &Path, current: bool) -> (FilmRow, f64) {
        let (position, known, seen) = self.memory.borrow().progress(&path.to_string_lossy());
        let found = self.found_lengths.borrow().get(path).copied();
        let length = [self.duration.get(), found.unwrap_or(0.), known]
            .into_iter()
            .skip(usize::from(!current))
            .find(|length| *length > 0.);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let end = name_end(&name);
        let row = FilmRow {
            name: name.as_ref().into(),
            start: name[..name.len() - end.len()].into(),
            end: end.into(),
            length: length.map(clock).unwrap_or_default().into(),
            picture: self.list_pictures.borrow().get(path).unwrap_or_default(),
            part: if known > 0. {
                (position / known) as f32
            } else {
                0.
            },
            seen,
        };
        (row, length.unwrap_or(0.))
    }

    /// Shows what is new about one film, wherever it is by now, and leaves all other rows alone.
    fn show_film(&self, ui: &AppWindow, path: &Path) {
        let files = self.files.borrow();
        let Some(index) = files.iter().position(|other| other == path) else {
            return;
        };
        // The mark in the list follows a little later.
        let current = path
            .to_string_lossy()
            .eq_ignore_ascii_case(&self.path.borrow());
        let (row, length) = self.film_row(path, current);
        ui.get_list_rows().set_row_data(index, row);
        let mut lengths = self.list_lengths.borrow_mut();
        if let Some(known) = lengths.get_mut(index)
            && *known != length
        {
            *known = length;
            ui.set_list_text(total(&lengths).into());
        }
    }

    /// The length of the film that plays is known.
    pub fn list_length_known(&self, ui: &AppWindow) {
        if !ui.get_list_open() {
            return;
        }
        let place = folder::place(&self.files.borrow(), &self.path.borrow());
        let path = place.map(|place| self.files.borrow()[place].clone());
        if let Some(path) = path {
            self.show_film(ui, &path);
        }
    }

    /// Asks for the pictures of the rows in view that have none yet.
    pub fn want_list_pictures(&self, ui: &AppWindow) {
        if !ui.get_list_open() || ui.get_menu() == 4 {
            return;
        }
        let scale = f64::from(ui.window().scale_factor());
        let requests: VecDeque<_> = self
            .without_picture(ui)
            .into_iter()
            .map(|path| Request {
                path: path.to_string_lossy().into_owned(),
                time: 0.,
                width: (ROOM.0 * scale) as u32,
                height: (ROOM.1 * scale) as u32,
                turn: 0,
                exact: false,
                key: Key::Film(path),
            })
            .collect();
        if let Some(previews) = &mut *self.previews.borrow_mut() {
            previews.later(requests);
        }
    }

    /// The films in view that have no picture. Those of the others are in use.
    fn without_picture(&self, ui: &AppWindow) -> Vec<PathBuf> {
        let mut found = self.list_pictures.borrow_mut();
        let files = self.files.borrow();
        let top = ui.get_list_top().max(0) as usize;
        let rows = (ui.get_list_height() / ROW) as usize + 1;
        let films = files.iter().skip(top).take(rows.max(IN_VIEW));
        films.filter(|path| !found.uses(path)).cloned().collect()
    }

    pub fn list_picture_ready(&self, path: PathBuf, picture: Image, length: f64) {
        if length > 0. {
            self.found_lengths.borrow_mut().insert(path.clone(), length);
        }
        let Some(ui) = self.ui.upgrade() else { return };
        let open = ui.get_list_open();
        if open {
            self.without_picture(&ui);
        }
        let gone = self
            .list_pictures
            .borrow_mut()
            .insert(path.clone(), picture);
        if open {
            self.show_film(&ui, &path);
            // Its row would keep the picture in memory.
            if let Some(gone) = gone {
                self.show_film(&ui, &gone);
            }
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
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.get_list_open() {
            self.show_list();
        } else {
            // The rows are made when it opens.
            self.show_place(&ui);
        }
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
        assert!(!total(&[60., 0., 60.]).contains('·'));
        assert!(total(&[3600., 1800.]).contains("30"));
    }

    #[test]
    fn pictures_out_of_view_for_longest_leave_first() {
        let film = |number: usize| PathBuf::from(number.to_string());
        let mut pictures = Pictures::default();
        for number in 0..KEPT_PICTURES {
            assert_eq!(pictures.insert(film(number), number), None);
        }
        // The first ones are in view again.
        assert!((0..IN_VIEW).all(|number| pictures.uses(&film(number))));
        assert!(!pictures.uses(&film(KEPT_PICTURES)));
        for number in KEPT_PICTURES..2 * KEPT_PICTURES - IN_VIEW {
            let gone = pictures.insert(film(number), number);
            assert_eq!(gone, Some(film(number - KEPT_PICTURES + IN_VIEW)));
        }
        assert_eq!(pictures.kept.len(), KEPT_PICTURES);
        assert!((0..IN_VIEW).all(|number| pictures.get(&film(number)) == Some(number)));
        // One that is there already takes nobody's place.
        assert_eq!(pictures.insert(film(3), 7), None);
        assert_eq!(pictures.get(&film(3)), Some(7));
    }
}
