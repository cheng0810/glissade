//! What Glissade keeps between launches: `settings.txt`, and where each film stopped in `films.txt`.
use crate::{Settings, View, keys::Keys, settings, view};
use std::{fmt::Write, path::PathBuf};

const KEPT_FILMS: usize = 300;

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
}

/// A film to go on with: where it is, where it stopped, and how long it is.
pub type Unfinished = (String, f64, f64);

pub struct Memory {
    folder: Option<PathBuf>,
    pub volume: f64,
    pub subtitle_scale: f64,
    pub settings: Settings,
    pub keys: Keys,
    /// The latest first.
    films: Vec<Film>,
    saved: (String, String),
}

/// Tests keep theirs apart from the user's.
pub fn folder() -> Option<PathBuf> {
    match std::env::var_os("GLISSADE_DATA") {
        Some(folder) => Some(folder.into()),
        None => Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Glissade")),
    }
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
            films: Vec::new(),
            saved: Default::default(),
        };
        for (key, value) in saved.0.lines().filter_map(|line| line.split_once('=')) {
            let known = settings::read(&mut memory.settings, key, value);
            if known || memory.keys.read(key, value) {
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
                Some(Film {
                    position,
                    delay,
                    path,
                    duration: duration.unwrap_or(0.),
                    view: view.unwrap_or_else(view::usual),
                    seen,
                })
            })
            .take(KEPT_FILMS)
            .collect();
        memory.saved = saved;
        memory
    }

    fn texts(&self) -> (String, String) {
        let settings = format!(
            "volume={:.0}\nsubtitle-scale={:.2}\n{}{}",
            self.volume,
            self.subtitle_scale,
            settings::text(&self.settings),
            self.keys.text()
        );
        let mut films = String::new();
        for film in &self.films {
            let _ = writeln!(
                films,
                "{:.1}\t{:.1}\t{}\t{:.1}{}{}",
                film.position,
                film.delay,
                film.path,
                film.duration,
                view::text(&film.view),
                match film.seen {
                    true if film.view == view::usual() => "\t\tseen",
                    true => "\tseen",
                    false => "",
                }
            );
        }
        (settings, films)
    }

    pub fn loudest(&self) -> f64 {
        if self.settings.boost { 150. } else { 100. }
    }

    pub fn forget_films(&mut self) {
        self.films.clear();
    }

    /// Where a film stopped, and the delay of its subtitles.
    pub fn film(&self, path: &str) -> (f64, f64) {
        self.films
            .iter()
            .find(|film| film.path.eq_ignore_ascii_case(path))
            .map_or((0., 0.), |film| (film.position, film.delay))
    }

    /// How a film was shown.
    pub fn view(&self, path: &str) -> View {
        let mut films = self.films.iter();
        films
            .find(|film| film.path.eq_ignore_ascii_case(path))
            .map_or_else(view::usual, |film| film.view.clone())
    }

    /// Where a film stopped, how long it is, and whether it was seen to its end.
    pub fn progress(&self, path: &str) -> (f64, f64, bool) {
        let mut films = self.films.iter();
        films
            .find(|film| film.path.eq_ignore_ascii_case(path))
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

    pub fn keep_film(
        &mut self,
        path: &str,
        position: f64,
        delay: f64,
        duration: f64,
        view: View,
        ended: bool,
    ) {
        let seen = ended || position == 0. && self.progress(path).2;
        self.films
            .retain(|film| !film.path.eq_ignore_ascii_case(path));
        if position > 0. || delay != 0. || view != view::usual() || seen {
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
                },
            );
            self.films.truncate(KEPT_FILMS);
        }
    }

    /// Writes what changed. Each file is replaced at once, never left half written.
    pub fn save(&mut self) {
        let Some(folder) = &self.folder else { return };
        let texts = self.texts();
        for (name, new, old) in [
            ("settings.txt", &texts.0, &self.saved.0),
            ("films.txt", &texts.1, &self.saved.1),
        ] {
            if new != old {
                let part = folder.join(format!("{name}.new"));
                let _ = std::fs::create_dir_all(folder);
                if std::fs::write(&part, new).is_ok() {
                    let _ = std::fs::rename(part, folder.join(name));
                }
            }
        }
        self.saved = texts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_and_choices_survive_saving() {
        let mut memory = Memory::parse(None, Default::default());
        memory.volume = 70.;
        memory.subtitle_scale = 1.3;
        memory.settings.skip = 30;
        assert!(memory.keys.assign(0, "p"));
        let turned = View {
            turn: 1,
            ..view::usual()
        };
        memory.keep_film("C:\\a.mkv", 61.5, -0.5, 200., view::usual(), false);
        memory.keep_film("C:\\山谷 清晨.mkv", 100., 0., 5400., turned.clone(), false);
        let latest = memory.unfinished()[0].clone();
        assert_eq!(latest, ("C:\\山谷 清晨.mkv".into(), 100., 5400.));
        let read = Memory::parse(None, memory.texts());
        assert_eq!((read.volume, read.subtitle_scale), (70., 1.3));
        assert_eq!(read.films, memory.films);
        assert_eq!(read.settings, memory.settings);
        assert_eq!(read.keys, memory.keys);
        assert_eq!(read.film("c:\\A.mkv"), (61.5, -0.5));
        assert_eq!(read.film("C:\\b.mkv"), (0., 0.));
        // Seen to the end, with subtitles in time: nothing to keep.
        memory.keep_film("C:\\a.mkv", 0., 0., 200., view::usual(), false);
        assert_eq!(memory.films.len(), 1);
        // But not how it was turned.
        memory.keep_film("C:\\山谷 清晨.mkv", 0., 0., 5400., turned.clone(), false);
        assert_eq!(memory.view("C:\\山谷 清晨.mkv"), turned);
        // Nor that it was seen to its end, until it is seen again.
        for name in ["C:\\b.mkv", "C:\\山谷 清晨.mkv"] {
            let view = memory.view(name);
            memory.keep_film(name, 0., 0., 90., view.clone(), true);
            let mut read = Memory::parse(None, memory.texts());
            assert_eq!(read.films, memory.films);
            read.keep_film(name, 0., 0., 90., view.clone(), false);
            assert_eq!(read.progress(name), (0., 90., true));
            read.keep_film(name, 40., 0., 90., view, false);
            assert_eq!(read.progress(name), (40., 90., false));
        }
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
