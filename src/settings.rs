//! The choices of the settings panel: how they are saved, and what they mean to mpv.
use crate::Settings;
use slint::SharedString;

/// A value of `settings.txt`.
trait Kept: Sized {
    fn read(text: &str) -> Option<Self>;
    fn text(&self) -> String;
}
impl Kept for bool {
    fn read(text: &str) -> Option<Self> {
        match text {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        }
    }
    fn text(&self) -> String {
        if *self { "yes" } else { "no" }.into()
    }
}
impl Kept for i32 {
    fn read(text: &str) -> Option<Self> {
        text.parse().ok()
    }
    fn text(&self) -> String {
        self.to_string()
    }
}
impl Kept for f32 {
    fn read(text: &str) -> Option<Self> {
        text.parse().ok()
    }
    fn text(&self) -> String {
        self.to_string()
    }
}
impl Kept for SharedString {
    fn read(text: &str) -> Option<Self> {
        Some(text.into())
    }
    fn text(&self) -> String {
        self.to_string()
    }
}

macro_rules! settings {
    ($($name:ident: $default:expr $(, $range:expr)?;)*) => {
        pub fn defaults() -> Settings {
            Settings { $($name: $default,)* }
        }
        /// Returns whether the line was a setting. A value out of range is passed over.
        pub fn read(settings: &mut Settings, key: &str, value: &str) -> bool {
            $(if key == stringify!($name) {
                if let Some(value) = Kept::read(value) $(.filter(|value| $range.contains(value)))? {
                    settings.$name = value;
                }
                return true;
            })*
            false
        }
        pub fn text(settings: &Settings) -> String {
            let mut text = String::new();
            $(text += &format!("{}={}\n", stringify!($name), settings.$name.text());)*
            text
        }
    };
}
settings! {
    resume: true;
    // The next video, stop, or repeat.
    after: 0, (0..=2);
    skip: 10, [5, 10, 30];
    speed: 1., (0.25..=3.);
    hold: 2, [0, 2, 3];
    // Fast, standard or high.
    quality: 1, (0..=2);
    deband: true;
    brightness: 0, (-100..=100);
    contrast: 0, (-100..=100);
    saturation: 0, (-100..=100);
    deinterlace: 0, (0..=2);
    hardware: true;
    // The processor decodes light films, which then start sooner.
    quick: true;
    device: "auto".into();
    night: false;
    boost: false;
    sound_language: 0, (0..=5);
    stereo: false;
    sound_delay: 0., (-10. ..=10.);
    subtitle_language: 1, (0..=5);
    load_beside: true;
    font: 0, (0..=3);
    color: 0, (0..=2);
    outline: 1, (0..=2);
    shade: false;
    restyle: false;
    // Follow Windows, Chinese or English.
    language: 0, (0..=2);
    remember_window: true;
    single_window: true;
    updates: true;
    // On the bar, in place of the length of the film.
    time_left: false;
    idle: 1.2, (0.4..=10.);
    pictures: "".into();
}

/// In the order of `languages` in `ui/settings-panel.slint`. mpv takes the first that a file has.
const LANGUAGES: [&str; 6] = [
    "",
    "zh-TW,zh-Hant,cht,tc,zh-HK,zh,chi,zho",
    "zh-CN,zh-Hans,chs,sc,zh,chi,zho",
    "ja,jpn,jp",
    "en,eng",
    "ko,kor",
];
#[cfg(windows)]
const FONTS: [&str; 4] = ["Microsoft JhengHei UI", "PMingLiU", "DFKai-SB", "Segoe UI"];
/// Of the same kinds. Inter comes with Glissade, and distributions install the others. What a font
/// does not have is from Noto Sans CJK.
#[cfg(not(windows))]
const FONTS: [&str; 4] = ["Inter", "Noto Serif CJK TC", "AR PL UKai TW", "Noto Sans"];
pub fn font(index: i32) -> &'static str {
    FONTS[index as usize % FONTS.len()]
}
const COLORS: [&str; 3] = ["#FFFFFF", "#FFE59A", "#9FE0FF"];
const OUTLINES: [&str; 3] = ["1", "1.65", "3"];
/// Lifts quiet speech and lowers loud noise.
const NIGHT: &str = "lavfi=[dynaudnorm=g=5:f=250:r=0.9:p=0.5]";

/// The options behind the choices, always the same ones in the same order.
pub fn options(settings: &Settings) -> Vec<(&'static str, String)> {
    let flag = |on: bool| if on { "yes" } else { "no" };
    let pick = |values: &[&'static str], index: i32| values[index as usize % values.len()];
    let quality = |values: [&'static str; 3]| pick(&values, settings.quality);
    [
        (
            "scale",
            quality(["bilinear", "lanczos", "ewa_lanczossharp"]),
        ),
        ("dscale", quality(["bilinear", "hermite", "mitchell"])),
        ("cscale", quality(["bilinear", "", "ewa_lanczossharp"])),
        ("dither-depth", quality(["no", "auto", "auto"])),
        ("correct-downscaling", quality(["no", "yes", "yes"])),
        ("linear-downscaling", quality(["no", "yes", "yes"])),
        ("sigmoid-upscaling", quality(["no", "yes", "yes"])),
        ("hdr-compute-peak", quality(["no", "auto", "auto"])),
        ("deband", flag(settings.deband)),
        (
            "deinterlace",
            pick(&["auto", "yes", "no"], settings.deinterlace),
        ),
        ("hwdec", if settings.hardware { "auto-safe" } else { "no" }),
        ("af", if settings.night { NIGHT } else { "" }),
        ("volume-max", if settings.boost { "150" } else { "100" }),
        ("alang", pick(&LANGUAGES, settings.sound_language)),
        (
            "audio-channels",
            if settings.stereo {
                "stereo"
            } else {
                "auto-safe"
            },
        ),
        ("slang", pick(&LANGUAGES, settings.subtitle_language)),
        // Subtitles named like the video load by themselves.
        (
            "sub-auto",
            if settings.load_beside { "fuzzy" } else { "no" },
        ),
        #[cfg(windows)]
        ("sub-file-paths", crate::folder::SUBTITLE_FOLDERS),
        ("sub-font", pick(&FONTS, settings.font)),
        ("sub-color", pick(&COLORS, settings.color)),
        ("sub-outline-size", pick(&OUTLINES, settings.outline)),
        (
            "sub-border-style",
            if settings.shade {
                "background-box"
            } else {
                "outline-and-shadow"
            },
        ),
        (
            "sub-back-color",
            if settings.shade {
                "#80000000"
            } else {
                "#AF000000"
            },
        ),
        // Movable even in styled files. Lines with a position of their own stay there.
        (
            "sub-ass-override",
            if settings.restyle { "force" } else { "scale" },
        ),
        ("loop-file", if settings.after == 2 { "inf" } else { "no" }),
    ]
    .into_iter()
    .map(|(name, value)| (name, value.to_owned()))
    .chain([
        ("audio-device", settings.device.to_string()),
        ("speed", settings.speed.to_string()),
        ("brightness", settings.brightness.to_string()),
        ("contrast", settings.contrast.to_string()),
        ("saturation", settings.saturation.to_string()),
        ("audio-delay", format!("{:.1}", settings.sound_delay)),
    ])
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_saving_and_bad_ones_are_passed_over() {
        let mut settings = defaults();
        settings.skip = 30;
        settings.night = true;
        settings.idle = 2.4;
        settings.pictures = "D:\\圖 = 片".into();
        let mut again = defaults();
        for line in text(&settings).lines() {
            let (key, value) = line.split_once('=').unwrap();
            assert!(read(&mut again, key, value), "{line}");
        }
        assert_eq!(again, settings);
        for (key, value) in [
            ("skip", "7"),
            ("quality", "3"),
            ("deband", "maybe"),
            ("idle", "NaN"),
        ] {
            assert!(read(&mut again, key, value));
        }
        assert_eq!(again, settings);
        assert!(!read(&mut again, "future", "1"));
    }

    #[test]
    fn only_what_changed_differs() {
        let (before, mut after) = (defaults(), defaults());
        after.night = true;
        let changed: Vec<_> = options(&before)
            .into_iter()
            .zip(options(&after))
            .filter(|(old, new)| old != new)
            .map(|(_, new)| new)
            .collect();
        assert_eq!(changed, [("af", NIGHT.to_owned())]);
    }
}
