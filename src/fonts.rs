//! Which font writes what Segoe UI, the font of the interface, does not have.
use slint::fontique_011::fontique::{Collection, GenericFamily};

const CHINESE: &str = "Microsoft JhengHei UI";

/// Slint asks the font of the interface first, then these, then Windows. Without this font, Windows
/// chooses for Chinese.
pub fn prefer(fonts: &mut Collection) {
    append(fonts, CHINESE);
}

fn append(fonts: &mut Collection, name: &str) {
    if let Some(family) = fonts.family_id(name) {
        // Appending would put it before the fonts of the system.
        let mut families: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        families.push(family);
        fonts.set_generic_families(GenericFamily::SansSerif, families.into_iter());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::fontique_011::fontique::CollectionOptions;

    fn order(fonts: &mut Collection) -> Vec<String> {
        let families: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        families
            .into_iter()
            .filter_map(|family| fonts.family_name(family).map(str::to_owned))
            .collect()
    }

    fn system() -> Collection {
        Collection::new(CollectionOptions {
            shared: true,
            system_fonts: true,
        })
    }

    #[test]
    fn chinese_comes_after_the_fonts_for_latin() {
        let mut fonts = system();
        if fonts.family_id(CHINESE).is_none() {
            return;
        }
        let mut expected = order(&mut fonts);
        assert!(!expected.is_empty());
        expected.push(CHINESE.into());
        prefer(&mut fonts);
        assert!(order(&mut fonts).starts_with(&expected));
    }

    #[test]
    fn a_missing_font_changes_nothing() {
        let mut fonts = system();
        let before = order(&mut fonts);
        append(&mut fonts, "No Such Font");
        assert_eq!(order(&mut fonts), before);
    }
}
