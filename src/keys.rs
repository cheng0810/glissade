//! Which key does what. Escape, F11, Ctrl+O and Ctrl+, always work and cannot be given away.
use crate::lang::tr;
use slint::platform::Key;

/// The name in `settings.txt`, the texts and the usual key, in the order `run-action` in
/// `ui/main.slint` knows them by.
fn actions() -> [(&'static str, &'static str, char); 16] {
    [
        ("key_play", tr("播放／暫停", "Play or pause"), ' '),
        ("key_back", tr("倒退", "Back"), Key::LeftArrow.into()),
        ("key_forward", tr("快轉", "Forward"), Key::RightArrow.into()),
        ("key_louder", tr("大聲一點", "Louder"), Key::UpArrow.into()),
        (
            "key_quieter",
            tr("小聲一點", "Quieter"),
            Key::DownArrow.into(),
        ),
        (
            "key_previous",
            tr("上一部", "Previous video"),
            Key::PageUp.into(),
        ),
        ("key_next", tr("下一部", "Next video"), Key::PageDown.into()),
        ("key_frame_back", tr("上一格", "Previous frame"), ','),
        ("key_frame_forward", tr("下一格", "Next frame"), '.'),
        ("key_mute", tr("靜音", "Mute"), 'm'),
        ("key_fullscreen", tr("全螢幕", "Full screen"), 'f'),
        ("key_picture", tr("截圖", "Screenshot"), 's'),
        ("key_pin", tr("視窗置頂", "Keep on top"), 't'),
        ("key_mini", tr("迷你視窗", "Mini window"), 'p'),
        ("key_list", tr("播放清單", "Playlist"), 'l'),
        ("key_repeat", tr("重複一段", "Repeat a part"), 'r'),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keys(Vec<char>);

impl Default for Keys {
    fn default() -> Self {
        Self(actions().map(|(_, _, key)| key).to_vec())
    }
}

/// The key of an event, without the difference that Shift and Caps Lock make.
fn plain(text: &str) -> Option<char> {
    let mut letters = text.chars().flat_map(char::to_lowercase);
    let key = letters.next()?;
    letters.next().is_none().then_some(key)
}

fn may_be_used(key: char) -> bool {
    key >= ' ' && ![Key::F11, Key::Escape].map(char::from).contains(&key)
}

fn name(key: char) -> String {
    let known = [
        (' ', "Space"),
        (Key::LeftArrow.into(), "←"),
        (Key::RightArrow.into(), "→"),
        (Key::UpArrow.into(), "↑"),
        (Key::DownArrow.into(), "↓"),
        (Key::PageUp.into(), "Page Up"),
        (Key::PageDown.into(), "Page Down"),
        (Key::Home.into(), "Home"),
        (Key::End.into(), "End"),
        (Key::Insert.into(), "Insert"),
        (Key::Delete.into(), "Delete"),
    ];
    if let Some((_, name)) = known.iter().find(|(known, _)| *known == key) {
        return (*name).into();
    }
    let first = u32::from(char::from(Key::F1));
    match u32::from(key).checked_sub(first) {
        Some(number @ 0..24) => format!("F{}", number + 1),
        _ => key.to_uppercase().collect(),
    }
}

impl Keys {
    /// Returns whether the line was one of the keys.
    pub fn read(&mut self, setting: &str, value: &str) -> bool {
        let Some(action) = actions().iter().position(|(name, ..)| *name == setting) else {
            return false;
        };
        let key = u32::from_str_radix(value, 16).ok().and_then(char::from_u32);
        if let Some(key) = key.filter(|key| may_be_used(*key)) {
            // In exchange too: a new action may have the key that was chosen for another.
            self.give(action, key);
        }
        true
    }

    pub fn text(&self) -> String {
        let lines = actions().into_iter().zip(&self.0);
        lines
            .map(|((name, ..), key)| format!("{name}={:x}\n", u32::from(*key)))
            .collect()
    }

    pub fn action(&self, text: &str) -> Option<usize> {
        let key = plain(text)?;
        self.0.iter().position(|other| *other == key)
    }

    /// Gives a key to an action. One that had it gets the other key in exchange.
    pub fn assign(&mut self, action: usize, text: &str) -> bool {
        let Some(key) = plain(text).filter(|key| may_be_used(*key)) else {
            return false;
        };
        self.give(action, key);
        true
    }

    fn give(&mut self, action: usize, key: char) {
        if let Some(other) = self.0.iter().position(|other| *other == key) {
            self.0[other] = self.0[action];
        }
        self.0[action] = key;
    }

    /// What each action is called, and its key.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let rows = actions().into_iter().zip(&self.0);
        rows.map(|((_, label, _), key)| (label, name(*key)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_exchanged_and_saved() {
        let mut keys = Keys::default();
        assert_eq!(keys.action("F"), Some(10));
        // Muting takes the key of full screen, which gets the one of muting.
        assert!(keys.assign(9, "F"));
        assert_eq!((keys.action("f"), keys.action("m")), (Some(9), Some(10)));
        assert!(!keys.assign(9, "\u{1b}") && !keys.assign(9, "\u{10}"));
        let mut again = Keys::default();
        for line in keys.text().lines() {
            let (name, value) = line.split_once('=').unwrap();
            assert!(again.read(name, value));
        }
        assert_eq!(again, keys);
        assert!(!again.read("key_future", "61"));
        // From before there was a small window.
        let mut older = Keys::default();
        assert!(older.read("key_mute", "70"));
        assert_eq!((older.action("p"), older.action("m")), (Some(9), Some(13)));
    }

    #[test]
    fn keys_have_names() {
        assert_eq!(name(Key::F2.into()), "F2");
        assert_eq!(name('s'), "S");
        assert_eq!(name(' '), "Space");
    }
}
