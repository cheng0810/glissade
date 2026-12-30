//! The interface language. Texts are written in Chinese with their English beside them; those
//! in the `.slint` files are paired in `lang/en`.
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);
/// Chinese in every region and script.
#[cfg(windows)]
const LANG_CHINESE: u16 = 0x04;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Whether Windows itself is shown in a language other than Chinese.
#[cfg(windows)]
fn system_is_english() -> bool {
    // SAFETY: takes nothing and returns a number. Its low 10 bits are the language.
    unsafe { GetUserDefaultUILanguage() & 0x3FF != LANG_CHINESE }
}

/// The same for a Linux desktop, which names its language in the environment.
#[cfg(not(windows))]
fn system_is_english() -> bool {
    let named = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty());
    !named.is_some_and(|language| language.starts_with("zh"))
}

/// Follow the system, Chinese or English. Texts written before this keep their language.
pub(crate) fn choose(language: i32) {
    let english = match language {
        0 => system_is_english(),
        language => language == 2,
    };
    ENGLISH.store(english, Ordering::Relaxed);
    // The Chinese texts are the ones in the source, which an empty name selects.
    let _ = slint::select_bundled_translation(if english { "en" } else { "" });
}

pub(crate) fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub(crate) fn tr(chinese: &'static str, english: &'static str) -> &'static str {
    if self::english() { english } else { chinese }
}

/// `format!` with the text in both languages.
macro_rules! say {
    ($chinese:literal, $english:literal $($arguments:tt)*) => {
        if $crate::lang::english() {
            format!($english $($arguments)*)
        } else {
            format!($chinese $($arguments)*)
        }
    };
}

pub(crate) use say;

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    fn is_chinese(text: &str) -> bool {
        text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    }

    #[test]
    fn every_text_in_the_window_has_an_english_one() {
        let catalog = include_str!("../lang/en/LC_MESSAGES/glissade.po").replace("\r\n", "\n");
        let quoted = |line: &str, key: &str| {
            let text = line.strip_prefix(key)?.trim();
            Some(text.strip_prefix('"')?.strip_suffix('"')?.to_owned())
        };
        let mut english = HashMap::new();
        for entry in catalog.split("\n\n").skip(1) {
            let mut lines = entry.lines();
            let source = quoted(lines.next().unwrap(), "msgid").unwrap();
            let translated = quoted(lines.next().unwrap(), "msgstr").unwrap();
            assert!(
                !translated.is_empty() && !is_chinese(&translated),
                "{source}"
            );
            let holes = |text: &str| text.matches("{}").count();
            assert_eq!(holes(&source), holes(&translated), "{source}");
            assert!(english.insert(source, translated).is_none());
        }
        let mut found = 0;
        for file in std::fs::read_dir("ui").unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for (index, part) in text.split('"').enumerate().skip(1).step_by(2) {
                if !is_chinese(part) {
                    continue;
                }
                let before = text.split('"').nth(index - 1).unwrap();
                assert!(before.ends_with("@tr("), "{part} in {}", path.display());
                assert!(english.contains_key(part), "{part} has no English");
                found += 1;
            }
        }
        assert!(found > 60, "{found}");
    }
}
