//! The fonts of the interface and of subtitles: Inter for Latin, which comes with Glissade, and
//! Noto Sans CJK for Chinese, which distributions install.
use slint::fontique_011::fontique::{Blob, Collection, FontInfoOverride, GenericFamily};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// What `ui/` calls the font, so nothing there has to know about Linux.
const NAME: &str = "Segoe UI";
const CHINESE: &str = "Noto Sans CJK TC";
/// The variable of fontconfig, and the language whose shapes of the characters it prefers.
const LANGUAGE: (&str, &str) = ("FC_LANG", "zh-tw");
static CHOSEN: AtomicBool = AtomicBool::new(false);

/// Without this, fontconfig takes the Japanese shapes for Chinese unless the system is Chinese.
/// Subtitles have no other way to choose. Another choice of the user stays.
///
/// # Safety
/// No other thread may run yet.
pub unsafe fn choose_shapes() {
    if std::env::var_os(LANGUAGE.0).is_none() {
        unsafe { std::env::set_var(LANGUAGE.0, LANGUAGE.1) };
        CHOSEN.store(true, Ordering::Relaxed);
    }
}

/// Other programs choose for themselves.
pub fn leave_shapes(command: &mut std::process::Command) {
    if CHOSEN.load(Ordering::Relaxed) {
        command.env_remove(LANGUAGE.0);
    }
}

/// Slint asks the font of the interface first, then these, then fontconfig.
pub fn prefer(fonts: &mut Collection, folder: &Path) {
    register(fonts, folder);
    if let Some(chinese) = fonts.family_id(CHINESE) {
        let mut families: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        families.retain(|&family| family != chinese);
        families.insert(0, chinese);
        fonts.set_generic_families(GenericFamily::SansSerif, families.into_iter());
    }
}

/// Without the files, fontconfig chooses for Latin too.
fn register(fonts: &mut Collection, folder: &Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if let Ok(font) = std::fs::read(file.path()) {
            let name = FontInfoOverride {
                family_name: Some(NAME),
                ..Default::default()
            };
            fonts.register_fonts(Blob::new(Arc::new(font)), Some(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::fontique_011::fontique::CollectionOptions;

    #[test]
    fn inter_has_every_weight_of_the_interface() {
        let mut fonts = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        register(&mut fonts, Path::new("assets/linux/inter"));
        let family = fonts.family_by_name(NAME).unwrap();
        let mut weights: Vec<_> = family.fonts().iter().map(|f| f.weight().value()).collect();
        weights.sort_by(f32::total_cmp);
        assert_eq!(weights, [400., 600., 700.]);
    }

    /// How far a glyph moves the next one, from the tables of the font.
    fn advance(font: &[u8], glyph: u32) -> u16 {
        let short = |at: usize| u16::from_be_bytes([font[at], font[at + 1]]);
        let table = |name: &[u8]| {
            let mut entries = font[12..].chunks(16);
            let entry = entries.find(|entry| entry.starts_with(name)).unwrap();
            u32::from_be_bytes(entry[8..12].try_into().unwrap()) as usize
        };
        let last = u32::from(short(table(b"hhea") + 34)) - 1;
        short(table(b"hmtx") + 4 * glyph.min(last) as usize)
    }

    #[test]
    fn letters_stay_as_they_are_written() {
        for file in std::fs::read_dir("assets/linux/inter").unwrap() {
            let data = std::fs::read(file.unwrap().path()).unwrap();
            let short = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
            let entry = data[12..]
                .chunks(16)
                .find(|entry| entry.starts_with(b"GSUB"));
            let place = entry.unwrap()[8..12].try_into().unwrap();
            let table = u32::from_be_bytes(place) as usize;
            let features = table + usize::from(short(table + 6));
            let mut seen = 0;
            for at in (0..usize::from(short(features))).map(|index| features + 2 + 6 * index) {
                if data[at..].starts_with(b"calt") {
                    seen += 1;
                    let feature = features + usize::from(short(at + 4));
                    assert_eq!(short(feature + 2), 0, "-> would be an arrow");
                }
            }
            assert!(seen > 0);
        }
    }

    #[test]
    fn every_digit_is_as_wide_so_that_a_time_keeps_its_room() {
        let mut fonts = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        for file in std::fs::read_dir("assets/linux/inter").unwrap() {
            let data = std::fs::read(file.unwrap().path()).unwrap();
            let added = fonts.register_fonts(Blob::new(Arc::new(data.clone())), None);
            let known = added[0].1[0].charmap_index();
            let known = known.charmap(&data).unwrap();
            let widths: Vec<_> = ('0'..='9')
                .map(|digit| advance(&data, known.map(digit).unwrap()))
                .collect();
            assert!(
                widths[0] > 0 && widths.iter().all(|&width| width == widths[0]),
                "{widths:?}"
            );
        }
    }

    #[test]
    fn chinese_comes_before_what_the_system_chooses() {
        let mut fonts = Collection::new(CollectionOptions {
            shared: true,
            system_fonts: true,
        });
        let before: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        prefer(&mut fonts, Path::new("no such folder"));
        let after: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        match fonts.family_id(CHINESE) {
            Some(chinese) => assert_eq!(after[0], chinese),
            None => assert_eq!(after, before),
        }
        assert!(before.iter().all(|family| after.contains(family)));
    }
}
