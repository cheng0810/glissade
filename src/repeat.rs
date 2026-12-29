//! Repeats a part of the film, between a mark A and a mark B.
use crate::{AppWindow, Player, lang::tr, mpv::Value};

/// From A and B in seconds.
type Part = (f64, f64);

/// The least between the marks, in seconds.
const SHORTEST: f64 = 0.5;
/// What repeats where nobody speaks.
const USUAL: f64 = 10.;
/// Longer lines are not speech but, for example, a sign that stays.
const LONGEST_LINE: f64 = 30.;
/// How long after its end a line is still the one that was meant. Opening the menu takes a moment.
const JUST_NOW: f64 = 5.;

/// What to repeat at first: the line that is spoken, or a while from here.
fn begin(position: f64, line: Option<Part>, duration: f64) -> Part {
    let meant = line.filter(|(start, end)| {
        (SHORTEST..=LONGEST_LINE).contains(&(end - start))
            && (*start - 0.1..=end + JUST_NOW).contains(&position)
    });
    // In tenths, as they are shown.
    let start = meant.map_or(position.min(duration - USUAL), |line| line.0);
    let start = (start.max(0.) * 10.).floor() / 10.;
    let end = meant.map_or(start + USUAL, |line| line.1);
    (start, ((end * 10.).ceil() / 10.).min(duration))
}

/// Moves one mark, which stays on its side of the other.
fn moved((start, end): Part, second: bool, time: f64, duration: f64) -> Part {
    if second {
        (start, time.min(duration).max(start + SHORTEST))
    } else {
        (time.min(end - SHORTEST).max(0.), end)
    }
}

/// The times that mpv says a line of subtitles has.
fn read_line(text: &str) -> Option<Part> {
    let (start, end) = text.split_once(' ')?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

/// Like `1:31.0`.
fn exact(seconds: f64) -> String {
    let tenths = (seconds.max(0.) * 10.).round();
    format!("{}.{}", crate::clock((tenths / 10.).floor()), tenths % 10.)
}

impl Player {
    pub fn toggle_repeat(&self, ui: &AppWindow) {
        let (position, duration) = (self.position.get(), self.duration.get());
        if !self.ready.get() || !position.is_finite() || duration <= SHORTEST {
            return;
        }
        let part = match self.repeat.get() {
            Some(_) => None,
            None => Some(begin(position, self.line.get(), duration)),
        };
        self.set_repeat(part);
        if let Some((start, _)) = part {
            self.go_to(start);
            self.mpv.set("pause", "no");
        }
        let word = if part.is_some() {
            tr("重複這一段", "Repeating this part")
        } else {
            tr("不再重複", "Repeat off")
        };
        ui.invoke_show_repeat(word.into());
        self.wake();
    }

    /// Puts a mark at a part of the timeline.
    pub fn move_repeat(&self, second: bool, part: f32) {
        self.put_mark(second, f64::from(part) * self.duration.get());
    }

    /// Moves a mark by half seconds.
    pub fn step_repeat(&self, second: bool, by: i32) {
        if let Some((start, end)) = self.repeat.get() {
            let time = if second { end } else { start };
            self.put_mark(second, time + 0.5 * f64::from(by));
        }
    }

    /// Plays from the first mark, or up to the second.
    pub fn hear_repeat(&self, second: bool) {
        if let Some((start, end)) = self.repeat.get() {
            self.go_to(if second { start.max(end - 2.) } else { start });
            self.mpv.set("pause", "no");
        }
    }

    fn put_mark(&self, second: bool, time: f64) {
        let Some(part) = self.repeat.get() else {
            return;
        };
        let (start, end) = moved(part, second, time, self.duration.get());
        self.set_repeat(Some((start, end)));
        // A new beginning is heard at once. mpv does not go back from behind a new end.
        if !second || self.position.get() >= end {
            self.go_to(start);
        }
        self.wake();
    }

    pub fn set_repeat(&self, part: Option<Part>) {
        self.repeat.set(part);
        let text = |time: Option<f64>| time.map_or("no".to_owned(), |time| format!("{time:.3}"));
        self.mpv.set("ab-loop-a", &text(part.map(|part| part.0)));
        self.mpv.set("ab-loop-b", &text(part.map(|part| part.1)));
        if let Some(ui) = self.ui.upgrade() {
            self.show_repeat(&ui);
        }
    }

    /// Shows the marks on the timeline, and their times.
    pub fn show_repeat(&self, ui: &AppWindow) {
        let duration = self.duration.get();
        let part = self.repeat.get().filter(|_| duration > 0.);
        let share = |time: Option<f64>| time.map_or(-1., |time| (time / duration) as f32);
        ui.set_repeat_from(share(part.map(|part| part.0)));
        ui.set_repeat_to(share(part.map(|part| part.1)));
        if let Some((start, end)) = part {
            ui.set_repeat_from_text(exact(start).into());
            ui.set_repeat_to_text(exact(end).into());
        }
    }

    /// A line of subtitles appeared. mpv knows when it began and ends.
    pub fn ask_line(&self) {
        self.mpv.expand("${=sub-start} ${=sub-end}");
    }

    pub fn note_line(&self, times: &Value) {
        self.line.set(times.text().and_then(read_line));
    }

    pub fn go_to(&self, time: f64) {
        self.mpv
            .command(&["seek", &format!("{time:.3}"), "absolute+exact"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn begins_with_the_line_that_was_meant() {
        assert_eq!(begin(92., Some((91.04, 93.51)), 200.), (91., 93.6));
        // It ended while the menu was opened.
        assert_eq!(begin(96., Some((91., 93.5)), 200.), (91., 93.5));
        assert_eq!(begin(99., Some((91., 93.5)), 200.), (99., 109.));
        assert_eq!(begin(50., Some((0., 60.)), 200.), (50., 60.));
        assert_eq!(begin(50.27, None, 200.), (50.2, 60.2));
        assert_eq!(begin(197., None, 200.), (190., 200.));
        assert_eq!(begin(3., None, 6.), (0., 6.));
    }

    #[test]
    fn marks_do_not_pass_each_other() {
        assert_eq!(moved((10., 20.), false, 30., 60.), (19.5, 20.));
        assert_eq!(moved((10., 20.), true, 5., 60.), (10., 10.5));
        assert_eq!(moved((10., 20.), true, 70., 60.), (10., 60.));
        assert_eq!(moved((0.2, 20.), false, -0.3, 60.), (0., 20.));
    }

    #[test]
    fn times() {
        assert_eq!(read_line("91.5 93.25"), Some((91.5, 93.25)));
        assert_eq!(read_line("(unavailable) (unavailable)"), None);
        assert_eq!(exact(91.), "1:31.0");
        assert_eq!(exact(59.96), "1:00.0");
        assert_eq!(exact(3661.5), "1:01:01.5");
    }
}
