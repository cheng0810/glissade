//! Repeats a part of the film, from a mark A to a mark B.
use crate::{AppWindow, Player, clock, lang::tr, say};

/// Marks closer together than this, in seconds, are one place.
const SHORTEST: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat {
    #[default]
    Off,
    From(f64),
    Between(f64, f64),
}

impl Repeat {
    /// What one more press does: mark A, mark B, end. B may be before A, and a second press at
    /// the same place takes A away again.
    fn press(self, position: f64) -> Self {
        match self {
            Self::Off => Self::From(position),
            Self::From(start) if (position - start).abs() >= SHORTEST => {
                Self::Between(start.min(position), start.max(position))
            }
            _ => Self::Off,
        }
    }

    /// Moves one mark, which stays on its side of the other.
    fn moved(self, second: bool, time: f64) -> Self {
        match self {
            Self::Off => Self::Off,
            Self::From(_) => Self::From(time),
            Self::Between(start, _) if second => Self::Between(start, time.max(start + SHORTEST)),
            Self::Between(_, end) => Self::Between(time.min(end - SHORTEST).max(0.), end),
        }
    }
}

impl Player {
    pub fn press_repeat(&self, ui: &AppWindow) {
        let position = self.position.get();
        if !self.ready.get() || !position.is_finite() {
            return;
        }
        let repeat = self.repeat.get().press(position);
        self.set_repeat(repeat);
        let (word, detail) = match repeat {
            Repeat::Off => (tr("不再重複", "Repeat off").to_owned(), String::new()),
            Repeat::From(start) => {
                let start = clock(start);
                (say!("起點 {start}", "Start {start}"), String::new())
            }
            Repeat::Between(start, end) => {
                self.go_to(start);
                self.mpv.set("pause", "no");
                let detail = format!("{} – {}", clock(start), clock(end));
                (tr("重複", "Repeat").to_owned(), detail)
            }
        };
        ui.invoke_show_repeat(word.into(), detail.into());
        self.wake();
    }

    pub fn move_repeat(&self, second: bool, part: f32) {
        let time = f64::from(part) * self.duration.get();
        let repeat = self.repeat.get().moved(second, time);
        self.set_repeat(repeat);
        // A new beginning is heard at once. mpv does not go back from behind a new end.
        if let Repeat::Between(start, end) = repeat
            && (!second || self.position.get() >= end)
        {
            self.go_to(start);
        }
        self.wake();
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        self.repeat.set(repeat);
        // mpv would also repeat from A alone, at the end of the film.
        let (start, end) = match repeat {
            Repeat::Between(start, end) => (format!("{start:.3}"), format!("{end:.3}")),
            _ => ("no".to_owned(), "no".to_owned()),
        };
        self.mpv.set("ab-loop-a", &start);
        self.mpv.set("ab-loop-b", &end);
        if let Some(ui) = self.ui.upgrade() {
            self.show_repeat(&ui);
        }
    }

    /// Shows the marks on the timeline.
    pub fn show_repeat(&self, ui: &AppWindow) {
        let part = |time: f64| match self.duration.get() {
            duration if duration > 0. => (time / duration) as f32,
            _ => -1.,
        };
        let (start, end) = match self.repeat.get() {
            Repeat::Off => (-1., -1.),
            Repeat::From(start) => (part(start), -1.),
            Repeat::Between(start, end) => (part(start), part(end)),
        };
        ui.set_repeat_from(start);
        ui.set_repeat_to(end);
    }

    fn go_to(&self, time: f64) {
        self.mpv
            .command(&["seek", &format!("{time:.3}"), "absolute+exact"]);
    }
}

#[cfg(test)]
mod tests {
    use super::Repeat::{Between, From, Off};

    #[test]
    fn presses_mark_and_end() {
        assert_eq!(Off.press(66.), From(66.));
        assert_eq!(From(66.).press(124.), Between(66., 124.));
        assert_eq!(From(66.).press(20.), Between(20., 66.));
        assert_eq!(From(66.).press(66.2), Off);
        assert_eq!(Between(66., 124.).press(80.), Off);
    }

    #[test]
    fn marks_do_not_pass_each_other() {
        assert_eq!(Between(10., 20.).moved(false, 30.), Between(19.5, 20.));
        assert_eq!(Between(10., 20.).moved(true, 5.), Between(10., 10.5));
        assert_eq!(Between(10., 20.).moved(true, 25.), Between(10., 25.));
        assert_eq!(From(10.).moved(false, 12.), From(12.));
        assert_eq!(Off.moved(true, 12.), Off);
    }
}
