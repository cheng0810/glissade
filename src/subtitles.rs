//! The subtitles of a film: what they are called, their order in the menu, and a second one that
//! shows above the first.
use crate::{AppWindow, Player, Track, lang, mpv::Value, name_end, refill, say, tr};
use slint::Model;
use std::{
    cell::{Cell, RefCell},
    path::Path,
};

/// How many the menu lists before it folds the others away. One more needs no fold.
const LISTED: usize = 5;
/// The size of the second beside the first.
const SECOND: f64 = 0.75;
/// The height of a line and the margin below it in a window 720 high. Both are mpv's own.
const LINE: f64 = 38.;
const MARGIN: f64 = 34.;
const APART: f64 = 6.;

/// The codes of ISO 639 in films, how speakers write their language, and its English name.
const LANGUAGES: &[(&str, &str, &str)] = &[
    ("en eng", "English", "English"),
    ("ja jpn jp", "日本語", "Japanese"),
    ("ko kor", "한국어", "Korean"),
    ("yue", "粵語", "Cantonese"),
    ("ar ara", "العربية", "Arabic"),
    ("bg bul", "Български", "Bulgarian"),
    ("bn ben", "বাংলা", "Bengali"),
    ("bs bos", "Bosanski", "Bosnian"),
    ("ca cat", "Català", "Catalan"),
    ("cs cze ces", "Čeština", "Czech"),
    ("cy wel cym", "Cymraeg", "Welsh"),
    ("da dan", "Dansk", "Danish"),
    ("de ger deu", "Deutsch", "German"),
    ("el gre ell", "Ελληνικά", "Greek"),
    ("es spa", "Español", "Spanish"),
    ("et est", "Eesti", "Estonian"),
    ("eu baq eus", "Euskara", "Basque"),
    ("fa per fas", "فارسی", "Persian"),
    ("fi fin", "Suomi", "Finnish"),
    ("fil tl tgl", "Filipino", "Filipino"),
    ("fr fre fra", "Français", "French"),
    ("ga gle", "Gaeilge", "Irish"),
    ("gl glg", "Galego", "Galician"),
    ("he heb iw", "עברית", "Hebrew"),
    ("hi hin", "हिन्दी", "Hindi"),
    ("hr hrv scr", "Hrvatski", "Croatian"),
    ("hu hun", "Magyar", "Hungarian"),
    ("hy arm hye", "Հայերեն", "Armenian"),
    ("id ind in", "Indonesia", "Indonesian"),
    ("is ice isl", "Íslenska", "Icelandic"),
    ("it ita", "Italiano", "Italian"),
    ("ka geo kat", "ქართული", "Georgian"),
    ("kk kaz", "Қазақша", "Kazakh"),
    ("kn kan", "ಕನ್ನಡ", "Kannada"),
    ("la lat", "Latina", "Latin"),
    ("lt lit", "Lietuvių", "Lithuanian"),
    ("lv lav", "Latviešu", "Latvian"),
    ("mk mac mkd", "Македонски", "Macedonian"),
    ("ml mal", "മലയാളം", "Malayalam"),
    ("mn mon", "Монгол", "Mongolian"),
    ("mr mar", "मराठी", "Marathi"),
    ("ms may msa", "Melayu", "Malay"),
    ("nl dut nld", "Nederlands", "Dutch"),
    ("no nor nb nob nn nno", "Norsk", "Norwegian"),
    ("pl pol", "Polski", "Polish"),
    ("pt por", "Português", "Portuguese"),
    ("ro rum ron", "Română", "Romanian"),
    ("ru rus", "Русский", "Russian"),
    ("sk slo slk", "Slovenčina", "Slovak"),
    ("sl slv", "Slovenščina", "Slovenian"),
    ("sq alb sqi", "Shqip", "Albanian"),
    ("sr srp scc", "Српски", "Serbian"),
    ("sv swe", "Svenska", "Swedish"),
    ("ta tam", "தமிழ்", "Tamil"),
    ("te tel", "తెలుగు", "Telugu"),
    ("th tha", "ไทย", "Thai"),
    ("tr tur", "Türkçe", "Turkish"),
    ("uk ukr", "Українська", "Ukrainian"),
    ("ur urd", "اردو", "Urdu"),
    ("vi vie", "Tiếng Việt", "Vietnamese"),
];
const TRADITIONAL: &str = "繁體中文";
const SIMPLIFIED: &str = "簡體中文";
/// In the order of the choices for the first language in the settings.
const FIRST: [&str; 6] = ["", TRADITIONAL, SIMPLIFIED, "日本語", "English", "한국어"];

/// The name of a language, and the part of the title that says more than that.
fn language(code: &str, title: Option<&str>) -> Option<(String, Option<String>)> {
    let code = code.to_ascii_lowercase().replace('_', "-");
    let (base, region) = code.split_once('-').unwrap_or((&code, ""));
    let told = title.unwrap_or("").to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| told.contains(word));
    let own = |name: &str| (name.to_owned(), title.map(str::to_owned));
    Some(match (base, region) {
        ("und" | "mis" | "mul" | "zxx" | "", _) => return None,
        ("cht" | "tc", _) => own(TRADITIONAL),
        ("chs" | "sc", _) => own(SIMPLIFIED),
        ("zh" | "chi" | "zho" | "cmn", _) => {
            let is = |scripts: &[&str]| region.split('-').any(|part| scripts.contains(&part));
            let name = if is(&["hant", "tw", "hk", "mo"]) {
                TRADITIONAL
            } else if is(&["hans", "cn", "sg"]) {
                SIMPLIFIED
            } else if says(&["trad", "hant", "cht", "繁"]) {
                TRADITIONAL
            } else if says(&["simp", "hans", "chs", "简", "簡"]) {
                SIMPLIFIED
            } else {
                "中文"
            };
            let only = [
                "traditional",
                "traditional chinese",
                "chinese (traditional)",
                "simplified",
                "simplified chinese",
                "chinese (simplified)",
                "chinese",
                "繁體",
                "繁中",
                "简体",
                "簡體",
                "简体中文",
            ];
            let more = title.filter(|_| !only.contains(&told.as_str()) && told != name);
            (name.to_owned(), more.map(str::to_owned))
        }
        ("pt", "br") | ("pob", _) => own("Português (Brasil)"),
        ("es", "419" | "mx") => own("Español (Latinoamérica)"),
        _ => {
            let known = LANGUAGES
                .iter()
                .find(|(codes, ..)| codes.split(' ').any(|known| known == base));
            let Some((_, name, english)) = known else {
                return Some(own(&code));
            };
            let more = title
                .filter(|_| told != name.to_lowercase() && told != english.to_lowercase())
                .map(str::to_owned)
                .or_else(|| (!region.is_empty()).then(|| region.to_uppercase()));
            ((*name).to_owned(), more)
        }
    })
}

/// What a track in the film is called, and what tells it from another of its name.
fn describe(track: &Value, id: i32) -> (String, Option<String>) {
    let title = track.get("title").text();
    let known = track
        .get("lang")
        .text()
        .and_then(|code| language(code, title));
    let (name, more) = match (known, title) {
        (Some(known), _) => known,
        (None, Some(title)) => (title.to_owned(), None),
        (None, None) => (say!("軌道 {id}", "Track {id}"), None),
    };
    let more = more.or_else(|| {
        if track.get("forced").flag() {
            Some(tr("強制", "Forced").to_owned())
        } else {
            let heard = track.get("hearing-impaired").flag();
            heard.then(|| "SDH".to_owned())
        }
    });
    (name, more)
}

pub fn file(track: &Value) -> Option<String> {
    let file = Path::new(track.get("external-filename").text()?);
    Some(file.file_name()?.to_string_lossy().into_owned())
}

/// All that is known about a track, in one line.
pub fn label(track: &Value, id: i32) -> String {
    file(track).unwrap_or_else(|| match describe(track, id) {
        (name, Some(more)) => format!("{name} · {more}"),
        (name, None) => name,
    })
}

struct Subtitle {
    id: i32,
    name: String,
    more: Option<String>,
    label: String,
    external: bool,
    /// 0 the first, 1 the second.
    shown: Option<i32>,
}

impl Subtitle {
    fn new(track: &Value) -> Self {
        let id = track.get("id").number().unwrap_or(0.) as i32;
        let file = file(track);
        let external = file.is_some();
        let (name, more) = file.map_or_else(|| describe(track, id), |file| (file, None));
        let shown = track.get("selected").flag();
        Self {
            id,
            name,
            more,
            label: label(track, id),
            external,
            shown: shown.then(|| track.get("main-selection").number().unwrap_or(0.) as i32),
        }
    }

    /// Finds it again the next time the film is opened.
    fn key(&self) -> String {
        if self.external {
            self.name.clone()
        } else {
            format!("#{}", self.id)
        }
    }
}

/// Those in use first, then files, then the languages the user reads, then the others by name.
fn arrange(subtitles: &mut [Subtitle], read: &[String]) {
    if subtitles.len() <= LISTED + 1 {
        return;
    }
    subtitles.sort_by_cached_key(|subtitle| {
        let place = match subtitle.shown {
            Some(shown) => shown as usize,
            None if subtitle.external => 2,
            None => {
                let place = read.iter().position(|name| *name == subtitle.name);
                3 + place.unwrap_or(read.len())
            }
        };
        // Files stay in their own order.
        let name = if subtitle.external {
            ""
        } else {
            &subtitle.name
        };
        (place, name.to_owned())
    });
}

/// For the menu. What tells two of one language apart shows only if there are two.
fn rows(subtitles: &[Subtitle]) -> Vec<Track> {
    let first = subtitles.iter().any(|subtitle| subtitle.shown == Some(0));
    subtitles
        .iter()
        .map(|subtitle| {
            let same = subtitles
                .iter()
                .filter(|other| other.name == subtitle.name && !other.external);
            let detail = match &subtitle.more {
                _ if subtitle.external || same.clone().count() < 2 => String::new(),
                Some(more) => more.clone(),
                // Those that say nothing are numbered, but for one.
                None => {
                    let place = same
                        .clone()
                        .filter(|other| other.more.is_none())
                        .position(|other| other.id == subtitle.id);
                    let number = place.unwrap_or(0) + 1;
                    if number > 1 {
                        number.to_string()
                    } else {
                        String::new()
                    }
                }
            };
            let end = if subtitle.external {
                name_end(&subtitle.name)
            } else {
                ""
            };
            Track {
                id: subtitle.id,
                start: subtitle.name[..subtitle.name.len() - end.len()].into(),
                end: end.into(),
                label: subtitle.label.as_str().into(),
                detail: detail.into(),
                selected: subtitle.shown == Some(0),
                second: subtitle.shown == Some(1),
                addable: first && subtitle.shown.is_none(),
            }
        })
        .collect()
}

/// How many lines of the usual size the text covers, from what mpv measured.
fn lines(measured: &Value, scale: f64) -> Option<f64> {
    let height = measured.get("y1").number()? - measured.get("y0").number()?;
    Some((height / (LINE * scale)).round().max(1.))
}

/// Where the second goes, in percent of the way up from the bottom as mpv counts it.
fn place(lines: f64, scale: f64, lift: f64) -> f64 {
    let rise = 100. * (lines * LINE + APART) * scale / (720. - MARGIN);
    (100. - lift - rise).max(0.)
}

/// What is known about the subtitles that show.
#[derive(Default)]
pub struct Shown {
    first: Cell<i32>,
    second: Cell<i32>,
    /// The first is drawn in the usual look, so its height can be told.
    plain: Cell<bool>,
    text: RefCell<String>,
    lines: Cell<f64>,
    lift: Cell<f64>,
    /// The order in the menu, which stays while it is open.
    order: RefCell<Vec<i32>>,
    /// The two for `films.txt`, or nothing.
    pub pair: RefCell<String>,
    /// The two to show once they are found.
    wanted: RefCell<String>,
    keys: RefCell<Vec<(String, i32)>>,
}

impl Player {
    /// Before a film opens.
    pub(crate) fn expect_subtitles(&self, pair: String) {
        self.shown.pair.take();
        self.shown.order.take();
        self.shown.wanted.replace(pair);
    }

    /// Shows the two that this film had the last time. Files may be found late.
    pub(crate) fn find_subtitles(&self) -> bool {
        let wanted = self.shown.wanted.borrow();
        let keys = self.shown.keys.borrow();
        let id = |key: &str| {
            keys.iter()
                .find(|known| known.0 == key)
                .map(|known| known.1)
        };
        let Some((Some(first), Some(second))) = wanted
            .split_once('|')
            .map(|(first, second)| (id(first), id(second)))
        else {
            return false;
        };
        self.show_pair(first, second);
        true
    }

    fn show_pair(&self, first: i32, second: i32) {
        // Neither can take the track of the other while it is in use.
        self.mpv.set("secondary-sid", "no");
        self.mpv.set("sid", &first.to_string());
        self.mpv.set("secondary-sid", &second.to_string());
    }

    pub(crate) fn list_subtitles(&self, ui: &AppWindow, tracks: &[&Value]) {
        let shown = &self.shown;
        let mut subtitles: Vec<_> = tracks.iter().map(|track| Subtitle::new(track)).collect();
        shown
            .keys
            .replace(subtitles.iter().map(|one| (one.key(), one.id)).collect());
        if self.ready.get() && self.find_subtitles() {
            shown.wanted.take();
        }
        let which = |place: i32| subtitles.iter().position(|one| one.shown == Some(place));
        let (first, second) = (which(0), which(1));
        let id = |at: Option<usize>| at.map_or(0, |at| subtitles[at].id);
        shown.first.set(id(first));
        shown.second.set(id(second));
        shown.pair.replace(match (first, second) {
            (Some(first), Some(second)) => {
                format!("{}|{}", subtitles[first].key(), subtitles[second].key())
            }
            _ => String::new(),
        });
        shown.plain.set(first.is_some_and(|first| {
            let codec = tracks[first].get("codec").text().unwrap_or("");
            let styled = matches!(codec, "ass" | "ssa") && !self.memory.borrow().settings.restyle;
            let drawn = ["pgs", "dvd", "dvb", "xsub"];
            !styled && !drawn.iter().any(|kind| codec.contains(kind))
        }));
        self.place_second(true);

        let order = shown.order.borrow().clone();
        let same =
            order.len() == subtitles.len() && subtitles.iter().all(|one| order.contains(&one.id));
        if same && ui.get_menu() == 1 {
            subtitles.sort_by_key(|one| order.iter().position(|id| *id == one.id));
        } else {
            arrange(&mut subtitles, &self.languages());
            shown
                .order
                .replace(subtitles.iter().map(|one| one.id).collect());
        }
        ui.set_subtitled(subtitles.iter().any(|one| one.shown.is_some()));
        let mut rows = rows(&subtitles);
        let more = if rows.len() > LISTED + 1 {
            rows.split_off(LISTED)
        } else {
            Vec::new()
        };
        ui.set_subtitles(refill(ui.get_subtitles(), rows));
        ui.set_folded_subtitle(more.iter().any(|one| one.selected));
        ui.set_more_subtitles(refill(ui.get_more_subtitles(), more));
    }

    /// The languages that the user reads, as far as Glissade can tell.
    fn languages(&self) -> Vec<String> {
        let memory = self.memory.borrow();
        let mut names = memory.languages.clone();
        names.push(FIRST[memory.settings.subtitle_language.clamp(0, 5) as usize].into());
        if !lang::english() {
            names.extend([TRADITIONAL, "中文", SIMPLIFIED].map(str::to_owned));
        }
        names.push("English".into());
        names
    }

    /// Keeps the languages that were chosen, the latest first.
    fn note_language(&self, ui: &AppWindow, id: i32) {
        let (listed, folded) = (ui.get_subtitles(), ui.get_more_subtitles());
        let mut tracks = listed.iter().chain(folded.iter());
        if let Some(track) = tracks.find(|track| track.id == id && track.end.is_empty()) {
            self.memory.borrow_mut().read_language(&track.start);
        }
    }

    pub(crate) fn choose_subtitle(&self, ui: &AppWindow, id: i32) {
        let shown = &self.shown;
        shown.wanted.take();
        if id == 0 {
            self.mpv.set("secondary-sid", "no");
            self.mpv.set("sid", "no");
            return;
        }
        if id == shown.second.get() && shown.first.get() != 0 {
            self.show_pair(id, shown.first.get());
        } else {
            self.mpv.set("sid", &id.to_string());
        }
        self.note_language(ui, id);
    }

    /// 0 for none.
    pub(crate) fn choose_second(&self, ui: &AppWindow, id: i32) {
        self.shown.wanted.take();
        if id == 0 {
            self.mpv.set("secondary-sid", "no");
        } else {
            self.mpv.set("secondary-sid", &id.to_string());
            self.note_language(ui, id);
        }
    }

    pub(crate) fn subtitle_text(&self, text: &str) {
        self.shown.text.replace(text.to_owned());
        self.place_second(true);
    }

    pub(crate) fn lift_subtitles(&self, lift: f64) {
        self.shown.lift.set(lift);
        self.mpv.set("sub-pos", &format!("{:.2}", 100. - lift));
        self.place_second(false);
    }

    pub(crate) fn scale_subtitles(&self, scale: f64) {
        self.mpv.set("sub-scale", &format!("{scale:.2}"));
        self.mpv.set("secondary-sub-scale", &second_scale(scale));
        self.place_second(true);
    }

    /// Keeps the second above the first, however many lines that has. Without a line to stand on
    /// it stays where it is above one. The first may have a look and a place of its own, and then
    /// the second is at the top.
    fn place_second(&self, changed: bool) {
        let shown = &self.shown;
        if shown.second.get() == 0 {
            return;
        }
        let scale = self.memory.borrow().subtitle_scale;
        if changed && shown.plain.get() {
            let text = shown.text.borrow();
            // Until mpv has measured it, which also tells where a long line is broken.
            shown.lines.set(text.lines().count().max(1) as f64);
            if !text.is_empty() {
                let font = self.memory.borrow().settings.font;
                let text = text
                    .replace('\\', "＼")
                    .replace('{', "（")
                    .replace('}', "）")
                    .replace('\n', "\\N");
                self.mpv.measure(&format!(
                    "{{\\an2\\b1\\fn{}\\fs{:.1}}}{text}",
                    crate::settings::font(font),
                    LINE * scale
                ));
            }
        }
        let at = if shown.plain.get() {
            place(shown.lines.get(), scale, shown.lift.get())
        } else {
            0.
        };
        self.mpv.set("secondary-sub-pos", &format!("{at:.2}"));
    }

    pub(crate) fn subtitle_measured(&self, measured: &Value) {
        let scale = self.memory.borrow().subtitle_scale;
        if let Some(lines) = lines(measured, scale)
            && self.shown.lines.replace(lines) != lines
        {
            self.place_second(false);
        }
    }
}

pub fn second_scale(scale: f64) -> String {
    format!("{:.3}", scale * SECOND)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(entries: &[(&str, &str)]) -> Value {
        Value::Map(
            entries
                .iter()
                .map(|(key, text)| (key.to_string(), Value::Text(text.to_string())))
                .collect(),
        )
    }

    fn named(entries: &[(&str, &str)]) -> String {
        label(&track(entries), 3)
    }

    #[test]
    fn tracks_are_named_by_language_and_title() {
        for (code, title, name) in [
            ("zh-TW", "", "繁體中文"),
            ("zh-Hant-HK", "", "繁體中文"),
            ("chi", "", "中文"),
            ("chi", "Traditional", "繁體中文"),
            ("chi", "简体中文", "簡體中文"),
            ("chi", "繁體 (Netflix)", "繁體中文 · 繁體 (Netflix)"),
            ("fre", "", "Français"),
            ("fre", "French", "Français"),
            ("spa", "Forced", "Español · Forced"),
            ("en-GB", "", "English · GB"),
            ("pt-BR", "", "Português (Brasil)"),
            ("qaa", "", "qaa"),
            ("und", "Signs", "Signs"),
            ("und", "", "軌道 3"),
        ] {
            let mut entries = vec![("lang", code)];
            entries.extend((!title.is_empty()).then_some(("title", title)));
            assert_eq!(named(&entries), name, "{code} {title}");
        }
        assert_eq!(named(&[]), "軌道 3");
        let file = [
            ("lang", "zh-TW"),
            ("title", "zh-TW.srt"),
            ("external-filename", "C:\\films\\film.zh-TW.srt"),
        ];
        assert_eq!(named(&file), "film.zh-TW.srt");
    }

    #[test]
    fn no_code_has_two_names() {
        let mut seen = std::collections::HashSet::new();
        for code in LANGUAGES.iter().flat_map(|(codes, ..)| codes.split(' ')) {
            assert!(seen.insert(code), "{code}");
        }
    }

    fn many(entries: &[(&str, &str, &str)]) -> Vec<Subtitle> {
        let tracks = entries
            .iter()
            .enumerate()
            .map(|(index, (code, title, file))| {
                let Value::Map(mut map) = track(&[("lang", code)]) else {
                    unreachable!()
                };
                map.insert("id".into(), Value::Number(index as f64 + 1.));
                for (key, text) in [("title", title), ("external-filename", file)] {
                    if !text.is_empty() {
                        map.insert(key.into(), Value::Text(text.to_string()));
                    }
                }
                Subtitle::new(&Value::Map(map))
            });
        tracks.collect()
    }

    #[test]
    fn what_the_user_needs_comes_first() {
        let mut subtitles = many(&[
            ("ara", "", ""),
            ("ger", "", ""),
            ("eng", "", ""),
            ("eng", "SDH", ""),
            ("jpn", "", ""),
            ("dan", "", ""),
            ("chi", "Traditional", ""),
            ("", "", "C:\\film.srt"),
        ]);
        subtitles[4].shown = Some(0);
        subtitles[1].shown = Some(1);
        arrange(&mut subtitles, &[TRADITIONAL.into(), "English".into()]);
        let names: Vec<_> = subtitles.iter().map(|one| one.label.as_str()).collect();
        assert_eq!(
            names,
            [
                "日本語",
                "Deutsch",
                "film.srt",
                "繁體中文",
                "English",
                "English · SDH",
                "Dansk",
                "العربية"
            ]
        );
        // Few stay in the order of the film.
        subtitles.truncate(6);
        subtitles.reverse();
        arrange(&mut subtitles, &["English".into()]);
        assert_eq!(subtitles[0].label, "English · SDH");
    }

    #[test]
    fn only_two_of_one_language_are_told_apart() {
        let details = |entries: &[(&str, &str, &str)]| {
            let rows = rows(&many(entries));
            let details = rows
                .iter()
                .map(|row| format!("{}+{}", row.start, row.detail));
            details.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            details(&[("eng", "SDH", ""), ("fre", "", "")]),
            "English+ Français+"
        );
        assert_eq!(
            details(&[("eng", "", ""), ("eng", "SDH", "")]),
            "English+ English+SDH"
        );
        assert_eq!(
            details(&[("eng", "", ""), ("eng", "", "")]),
            "English+ English+2"
        );
    }

    #[test]
    fn the_second_stays_above_the_first() {
        let up = |lines| 100. - place(lines, 1., 0.);
        assert!((up(1.) - 6.41).abs() < 0.01);
        assert!((up(2.) - up(1.) - 5.54).abs() < 0.01);
        assert!((place(1., 1., 0.) - place(1., 1., 10.) - 10.).abs() < 0.01);
        assert_eq!(place(40., 2., 0.), 0.);
    }
}
