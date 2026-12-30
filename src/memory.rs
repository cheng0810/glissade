//! What Glissade keeps between launches: `settings.txt`, and where each film stopped in `films.txt`.
use crate::{Settings, View, folder::same, keys::Keys, settings, view};
use std::{fmt::Write, path::PathBuf};

const KEPT_FILMS: usize = 300;
const KEPT_LANGUAGES: usize = 3;

#[derive(Clone, Debug, PartialEq)]
struct Film {
    position: f64,
    delay: f64,
    path: String,
    /// 0 when a version before this was kept wrote it.
    duration: f64,
    view: View,
    /// To its end.
    seen: bool,
    /// The two subtitles that showed together, or nothing.
    subtitles: String,
}

/// A film to go on with: where it is, where it stopped, and how long it is.
pub type Unfinished = (String, f64, f64);

pub struct Memory {
    folder: Option<PathBuf>,
    pub volume: f64,
    pub subtitle_scale: f64,
    pub settings: Settings,
    pub keys: Keys,
    /// Of the subtitles that were chosen, the latest first.
    pub languages: Vec<String>,
    /// The latest first.
    films: Vec<Film>,
    /// The film that was taken out last, and its place.
    taken_out: Option<(usize, Film)>,
    saved: (String, String),
}

/// Tests keep theirs apart from the user's.
pub fn folder() -> Option<PathBuf> {
    match std::env::var_os("GLISSADE_DATA") {
        Some(folder) => Some(folder.into()),
        #[cfg(windows)]
        None => Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Glissade")),
        #[cfg(not(windows))]
        None => Some(xdg("XDG_CONFIG_HOME", ".config")?.join("glissade")),
    }
}

/// A folder that the desktop may have moved. Only a whole path counts.
#[cfg(not(windows))]
pub fn xdg(name: &str, usual: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(usual)))
}

/// Where to continue, unless the film has hardly begun or is nearly over.
pub fn resume_point(position: f64, duration: f64) -> f64 {
    if position >= 10. && position <= duration * 0.95 {
        position
    } else {
        0.
    }
}

impl Memory {
    pub fn load() -> Self {
        let folder = folder();
        let read = |name: &str| {
            let file = folder.as_ref()?.join(name);
            std::fs::read_to_string(file).ok()
        };
        let texts = (
            read("settings.txt").unwrap_or_default(),
            read("films.txt").unwrap_or_default(),
        );
        Self::parse(folder, texts)
    }

    /// Unknown lines and values are passed over, so an older version can read a newer file.
    fn parse(folder: Option<PathBuf>, saved: (String, String)) -> Self {
        let mut memory = Self {
            folder,
            volume: 100.,
            subtitle_scale: 1.,
            settings: settings::defaults(),
            keys: Keys::default(),
            languages: Vec::new(),
            films: Vec::new(),
            taken_out: None,
            saved: Default::default(),
        };
        for (key, value) in saved.0.lines().filter_map(|line| line.split_once('=')) {
            let known = settings::read(&mut memory.settings, key, value);
            if known || memory.keys.read(key, value) {
                continue;
            }
            if key == "languages" {
                let names = value.split(',').filter(|name| !name.is_empty());
                memory.languages = names.take(KEPT_LANGUAGES).map(str::to_owned).collect();
                continue;
            }
            let Ok(value) = value.trim().parse::<f64>() else {
                continue;
            };
            match key {
                "volume" if (0. ..=150.).contains(&value) => memory.volume = value,
                "subtitle-scale" if (0.5..=2.).contains(&value) => memory.subtitle_scale = value,
                _ => {}
            }
        }
        memory.volume = memory.volume.min(memory.loudest());
        memory.films = saved
            .1
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let mut number = || parts.next()?.parse().ok().filter(|n: &f64| n.is_finite());
                let (position, delay) = (number()?, number()?);
                let path = parts.next()?.to_owned();
                let duration = parts.next().and_then(|n| n.parse().ok());
                let view = parts.next().and_then(view::read);
                let seen = parts.next() == Some("seen");
                let subtitles = parts.next().unwrap_or("").to_owned();
                Some(Film {
                    position,
                    delay,
                    path,
                    duration: duration.unwrap_or(0.),
                    view: view.unwrap_or_else(view::usual),
                    seen,
                    subtitles,
                })
            })
            .take(KEPT_FILMS)
            .collect();
        memory.saved = saved;
        memory
    }

    fn texts(&self) -> (String, String) {
        let settings = format!(
            "volume={:.0}\nsubtitle-scale={:.2}\nlanguages={}\n{}{}",
            self.volume,
            self.subtitle_scale,
            self.languages.join(","),
            settings::text(&self.settings),
            self.keys.text()
        );
        let mut films = String::new();
        for film in &self.films {
            // What is usual is left out at the end of the line.
            let view = view::text(&film.view);
            let seen = if film.seen { "seen" } else { "" };
            let more = format!("{}\t{seen}\t{}", view.trim_start(), film.subtitles);
            let _ = writeln!(
                films,
                "{:.1}\t{:.1}\t{}\t{:.1}{}",
                film.position,
                film.delay,
                film.path,
                film.duration,
                format!("\t{more}").trim_end_matches('\t'),
            );
        }
        (settings, films)
    }

    pub fn loudest(&self) -> f64 {
        if self.settings.boost { 150. } else { 100. }
    }

    pub fn forget_films(&mut self) {
        self.films.clear();
        self.taken_out = None;
    }

    /// Forgets everything about one film, until `put_back`.
    pub fn take_out(&mut self, path: &str) {
        let mut films = self.films.iter();
        if let Some(place) = films.position(|film| same(&film.path, path)) {
            self.taken_out = Some((place, self.films.remove(place)));
        }
    }

    /// Undoes the last `take_out`, unless the film was opened again since.
    pub fn put_back(&mut self) {
        let Some((place, film)) = self.taken_out.take() else {
            return;
        };
        let mut films = self.films.iter();
        if !films.any(|other| same(&other.path, &film.path)) {
            self.films.insert(place.min(self.films.len()), film);
            self.films.truncate(KEPT_FILMS);
        }
    }

    /// Where a film stopped, and the delay of its subtitles.
    pub fn film(&self, path: &str) -> (f64, f64) {
        self.films
            .iter()
            .find(|film| same(&film.path, path))
            .map_or((0., 0.), |film| (film.position, film.delay))
    }

    /// How a film was shown.
    pub fn view(&self, path: &str) -> View {
        let mut films = self.films.iter();
        films
            .find(|film| same(&film.path, path))
            .map_or_else(view::usual, |film| film.view.clone())
    }

    /// The two subtitles that a film showed together, or nothing.
    pub fn subtitles(&self, path: &str) -> String {
        let mut films = self.films.iter();
        films
            .find(|film| same(&film.path, path))
            .map_or_else(String::new, |film| film.subtitles.clone())
    }

    /// The user chose subtitles in this language.
    pub fn read_language(&mut self, name: &str) {
        self.languages.retain(|known| known != name);
        self.languages.insert(0, name.replace([',', '\n'], " "));
        self.languages.truncate(KEPT_LANGUAGES);
    }

    /// Where a film stopped, how long it is, and whether it was seen to its end.
    pub fn progress(&self, path: &str) -> (f64, f64, bool) {
        let mut films = self.films.iter();
        films
            .find(|film| same(&film.path, path))
            .map_or((0., 0., false), |film| {
                (film.position, film.duration, film.seen)
            })
    }

    /// The films that were not seen to the end, the latest first.
    pub fn unfinished(&self) -> Vec<Unfinished> {
        let films = self.films.iter().filter(|film| film.position > 0.);
        films
            .map(|film| (film.path.clone(), film.position, film.duration))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn keep_film(
        &mut self,
        path: &str,
        position: f64,
        delay: f64,
        duration: f64,
        view: View,
        subtitles: &str,
        ended: bool,
    ) {
        let seen = ended || position == 0. && self.progress(path).2;
        self.films.retain(|film| !same(&film.path, path));
        if position > 0. || delay != 0. || view != view::usual() || seen || !subtitles.is_empty() {
            let path = path.to_owned();
            self.films.insert(
                0,
                Film {
                    position,
                    delay,
                    path,
                    duration,
                    view,
                    seen,
                    subtitles: subtitles.to_owned(),
                },
            );
            self.films.truncate(KEPT_FILMS);
        }
    }

    /// Writes what changed. Each file is replaced at once, never left half written. One that could
    /// not be written is tried again the next time.
    pub fn save(&mut self) {
        let Some(folder) = &self.folder else { return };
        let texts = self.texts();
        for (name, new, saved) in [
            ("settings.txt", texts.0, &mut self.saved.0),
            ("films.txt", texts.1, &mut self.saved.1),
        ] {
            if new == *saved {
                continue;
            }
            let part = folder.join(format!("{name}.new"));
            let _ = std::fs::create_dir_all(folder);
            let written = std::fs::write(&part, &new);
            if written
                .and_then(|()| std::fs::rename(part, folder.join(name)))
                .is_ok()
            {
                *saved = new;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same file on Windows, where the case of letters makes no difference.
    fn other_case(path: &str) -> String {
        if cfg!(windows) {
            path.to_uppercase()
        } else {
            path.to_owned()
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn films_whose_names_differ_in_case_are_kept_apart() {
        let mut memory = Memory::parse(None, Default::default());
        memory.keep_film("/v/A/1.mkv", 60., 0., 200., view::usual(), "#2", false);
        memory.keep_film("/v/a/1.mkv", 90., 0., 200., view::usual(), "", false);
        assert_eq!(memory.film("/v/A/1.mkv"), (60., 0.));
        assert_eq!(memory.film("/v/a/1.mkv"), (90., 0.));
        assert_eq!(memory.subtitles("/v/A/1.mkv"), "#2");
        memory.take_out("/v/a/1.mkv");
        assert_eq!(memory.film("/v/A/1.mkv"), (60., 0.));
    }

    #[test]
    fn films_and_choices_survive_saving() {
        let mut memory = Memory::parse(None, Default::default());
        memory.volume = 70.;
        memory.subtitle_scale = 1.3;
        memory.settings.skip = 30;
        for name in ["English", "日本語", "English"] {
            memory.read_language(name);
        }
        assert!(memory.keys.assign(0, "p"));
        let turned = View {
            turn: 1,
            ..view::usual()
        };
        memory.keep_film(
            "C:\\a.mkv",
            61.5,
            -0.5,
            200.,
            view::usual(),
            "#2|a.srt",
            false,
        );
        memory.keep_film(
            "C:\\山谷 清晨.mkv",
            100.,
            0.,
            5400.,
            turned.clone(),
            "",
            false,
        );
        let latest = memory.unfinished()[0].clone();
        assert_eq!(latest, ("C:\\山谷 清晨.mkv".into(), 100., 5400.));
        let read = Memory::parse(None, memory.texts());
        assert_eq!((read.volume, read.subtitle_scale), (70., 1.3));
        assert_eq!(read.films, memory.films);
        assert_eq!(read.settings, memory.settings);
        assert_eq!(read.keys, memory.keys);
        assert_eq!(read.film(&other_case("C:\\a.mkv")), (61.5, -0.5));
        assert_eq!(read.film("C:\\b.mkv"), (0., 0.));
        assert_eq!(read.subtitles(&other_case("C:\\a.mkv")), "#2|a.srt");
        assert_eq!(read.languages, ["English", "日本語"]);
        // Seen to the end, with subtitles in time: nothing to keep.
        memory.keep_film("C:\\a.mkv", 0., 0., 200., view::usual(), "", false);
        assert_eq!(memory.films.len(), 1);
        // But not how it was turned.
        memory.keep_film(
            "C:\\山谷 清晨.mkv",
            0.,
            0.,
            5400.,
            turned.clone(),
            "",
            false,
        );
        assert_eq!(memory.view("C:\\山谷 清晨.mkv"), turned);
        // Nor that it was seen to its end, until it is seen again.
        for name in ["C:\\b.mkv", "C:\\山谷 清晨.mkv"] {
            let view = memory.view(name);
            memory.keep_film(name, 0., 0., 90., view.clone(), "", true);
            let mut read = Memory::parse(None, memory.texts());
            assert_eq!(read.films, memory.films);
            read.keep_film(name, 0., 0., 90., view.clone(), "", false);
            assert_eq!(read.progress(name), (0., 90., true));
            read.keep_film(name, 40., 0., 90., view, "", false);
            assert_eq!(read.progress(name), (40., 90., false));
        }
    }

    #[test]
    fn a_film_can_be_taken_out_and_put_back() {
        let mut memory = Memory::parse(None, Default::default());
        for name in ["C:\\c.mkv", "C:\\b.mkv", "C:\\a.mkv"] {
            memory.keep_film(name, 60., 0.5, 200., view::usual(), "", false);
        }
        let all = memory.films.clone();
        memory.take_out(&other_case("C:\\b.mkv"));
        assert_eq!(memory.film("C:\\b.mkv"), (0., 0.));
        assert!(!memory.texts().1.contains("b.mkv"));
        // One that is not there changes nothing, not even what can be put back.
        memory.take_out("C:\\d.mkv");
        memory.put_back();
        assert_eq!(memory.films, all);
        memory.put_back();
        assert_eq!(memory.films, all);
        // What was seen meanwhile counts.
        memory.take_out("C:\\b.mkv");
        memory.keep_film(
            &other_case("C:\\b.mkv"),
            90.,
            0.,
            200.,
            view::usual(),
            "",
            false,
        );
        memory.put_back();
        assert_eq!(memory.films.len(), 3);
        assert_eq!(memory.film("C:\\b.mkv"), (90., 0.));
        // Clearing the history is for good.
        memory.take_out("C:\\a.mkv");
        memory.forget_films();
        memory.put_back();
        assert_eq!(memory.films, []);
    }

    #[test]
    fn a_file_that_could_not_be_written_is_tried_again() {
        let folder = std::env::temp_dir().join(format!("glissade-memory-{}", std::process::id()));
        for (stuck, other) in [("films.txt", "settings.txt"), ("settings.txt", "films.txt")] {
            let _ = std::fs::remove_dir_all(&folder);
            // A folder with its name cannot be replaced by a file.
            std::fs::create_dir_all(folder.join(stuck)).unwrap();
            let mut memory = Memory::parse(Some(folder.clone()), Default::default());
            memory.volume = 70.;
            memory.keep_film("C:\\a.mkv", 60., 0., 200., view::usual(), "", false);
            memory.save();
            assert!(folder.join(stuck).is_dir() && folder.join(other).is_file());
            std::fs::remove_dir(folder.join(stuck)).unwrap();
            // What was written is not written again, and the rest is, though nothing changed.
            std::fs::remove_file(folder.join(other)).unwrap();
            memory.save();
            assert!(folder.join(stuck).is_file() && !folder.join(other).exists());
            let text = std::fs::read_to_string(folder.join(stuck)).unwrap();
            assert!(text.contains("volume=70") || text.contains("C:\\a.mkv"));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn damaged_files_are_passed_over() {
        let texts = (
            "volume=900\nfuture\nsubtitle-scale=x\n",
            "NaN\t0\ta\n5\n12\t0\tb\n",
        );
        let read = Memory::parse(None, (texts.0.into(), texts.1.into()));
        assert_eq!((read.volume, read.subtitle_scale), (100., 1.));
        assert_eq!(read.films.len(), 1);
        assert_eq!(read.unfinished(), [("b".into(), 12., 0.)]);
    }

    #[test]
    fn films_continue_only_in_between() {
        assert_eq!(resume_point(4., 3600.), 0.);
        assert_eq!(resume_point(1800., 3600.), 1800.);
        assert_eq!(resume_point(3550., 3600.), 0.);
        assert_eq!(resume_point(12., 0.), 0.);
    }
}
