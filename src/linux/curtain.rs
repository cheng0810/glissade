//! On Windows a plain window shows the first picture until OpenGL is ready. There is none here:
//! the picture shows with the first frame of the real window.
#![allow(dead_code)]
use crate::{still::Still, window_state::Placement};

pub struct Place {
    pub placement: Placement,
    pub glass: bool,
}

#[derive(Default)]
pub struct Opened;

impl Opened {
    pub fn tell(&self) {}
}

pub struct Curtain;

impl Curtain {
    pub fn show(_still: &Still, _place: &Place, _opened: &Opened) -> Option<Self> {
        None
    }

    pub fn wait(self, _opened: &Opened) {}
}
