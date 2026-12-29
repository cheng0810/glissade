//! Jumps to another place of the film, and the way back from the last one.
//!
//! Short steps, single frames, going on where a film stopped and the part that repeats are none.
use crate::{
    Player, clock,
    lang::{say, tr},
};
use std::cell::Cell;

#[derive(Default)]
pub struct Jumps {
    /// Where the film was before the last one.
    before: Cell<Option<f64>>,
    /// The timeline is held, and what it left is noted.
    dragging: Cell<bool>,
}

impl Jumps {
    /// Notes the place that is about to be left.
    fn leave(&self, position: f64) {
        if position.is_finite() {
            self.before.set(Some(position));
        }
    }

    /// The same for a step of dragging, of which only the first counts.
    fn drag(&self, position: f64, last: bool) {
        if !self.dragging.replace(!last) {
            self.leave(position);
        }
    }

    /// Another film has none.
    pub fn forget(&self) {
        self.before.set(None);
        self.dragging.set(false);
    }

    /// The left button was pressed. The end of what it dragged before may never have come.
    pub fn press(&self) {
        self.dragging.set(false);
    }
}

impl Player {
    /// Follows the pointer on the timeline, or goes where it was released.
    pub fn drag_to(&self, part: f32, last: bool) {
        self.jumps.drag(self.position.get(), last);
        let time = f64::from(part) * self.duration.get();
        if last {
            self.go_there(time);
        } else {
            let time = format!("{time:.3}");
            self.mpv.command(&["seek", &time, "absolute+keyframes"]);
        }
        self.wake();
    }

    /// Goes to a time, and notes the place for the way back.
    pub fn jump_to(&self, time: f64) {
        self.jumps.leave(self.position.get());
        self.go_there(time);
        self.wake();
    }

    /// The next jump may come before mpv tells the new place. A film that still opens has none.
    fn go_there(&self, time: f64) {
        self.go_to(time);
        if self.ready.get() {
            self.position.set(time);
        }
    }

    /// Goes to a tenth of the film, once its length is known.
    pub fn jump_to_tenth(&self, tenth: i32) {
        let duration = self.duration.get();
        if !self.ready.get() || duration <= 0. {
            return;
        }
        self.jump_to(duration * f64::from(tenth) / 10.);
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_show_jump(format!("{}%", tenth * 10).into());
        }
    }

    /// Goes to the place before the last jump. That is a jump too, so a second time returns.
    pub fn jump_back(&self) {
        let before = self.jumps.before.get().filter(|_| self.ready.get());
        let word = match before {
            Some(time) => {
                self.jump_to(time);
                say!("回到 {}", "Back to {}", clock(time))
            }
            None => tr("還沒有跳轉", "No jump to undo").to_owned(),
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_show_word(word.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_keeps_only_where_it_began() {
        let jumps = Jumps::default();
        jumps.drag(60., false);
        jumps.drag(300., false);
        jumps.drag(500., true);
        assert_eq!(jumps.before.get(), Some(60.));
        // The next one, also when the end of the last never came.
        jumps.drag(500., false);
        jumps.press();
        jumps.drag(700., false);
        assert_eq!(jumps.before.get(), Some(700.));
        jumps.forget();
        // Not before the film has a place.
        jumps.leave(f64::NAN);
        assert_eq!(jumps.before.get(), None);
    }
}
