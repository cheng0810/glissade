//! The media keys of keyboards and headphones. Not on Linux yet.
#![allow(dead_code)]
use crate::title_bar;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Play,
    Pause,
    Next,
    Previous,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub title: String,
    pub playing: bool,
    pub next: bool,
    pub previous: bool,
}

pub struct MediaKeys;

impl MediaKeys {
    pub fn new(
        _window: title_bar::Handle,
        _pressed: impl Fn(Press) + Send + 'static,
    ) -> Result<Self, ()> {
        Err(())
    }

    pub fn show(&mut self, _shown: Shown) -> Result<(), ()> {
        Ok(())
    }
}
