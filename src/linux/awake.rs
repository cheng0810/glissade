//! Keeps the screen on while a film plays. Not on Linux yet.
#[derive(Default)]
pub struct Awake;

impl Awake {
    pub fn keep(&self, _awake: bool) {}
}
