//! Whether the processor decodes a film, so that it starts sooner.
//!
//! On NVIDIA cards mpv needs CUDA to draw what the card decodes. Loading that holds up the window
//! for about 200 ms, right after the first picture. The processor decodes ordinary films with ease.
use crate::mpv::Value;

/// Pixels and pictures per second of the largest film that counts as light.
const PIXELS: f64 = 1920. * 1200.;
const RATE: f64 = 61.;
/// Logical processors of a computer that has some to spare.
const PROCESSORS: usize = 6;

/// Whether the film in mpv's `track-list` is light, once it has a video.
pub fn light(tracks: &Value) -> Option<bool> {
    let number = |track: &Value, name: &str| track.get(name).number();
    let mut videos = tracks
        .list()
        .iter()
        .filter(|track| track.get("type").text() == Some("video") && !track.get("albumart").flag())
        .peekable();
    videos.peek()?;
    Some(videos.all(|track| {
        // Some files do not tell the rate. Those have the usual ones.
        let size = number(track, "demux-w").zip(number(track, "demux-h"));
        track.get("codec").text() == Some("h264")
            && size.is_some_and(|(width, height)| width * height <= PIXELS)
            && number(track, "demux-fps").is_none_or(|rate| rate <= RATE)
    }))
}

/// Whether this computer decodes such a film with ease.
pub fn able() -> bool {
    std::thread::available_parallelism().is_ok_and(|count| count.get() >= PROCESSORS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(kind: &str, codec: &str, size: (f64, f64), rate: f64) -> Value {
        let text = |text: &str| Value::Text(text.into());
        let entries = [
            ("type", text(kind)),
            ("codec", text(codec)),
            ("demux-w", Value::Number(size.0)),
            ("demux-h", Value::Number(size.1)),
            ("demux-fps", Value::Number(rate)),
        ];
        Value::Map(entries.map(|(name, value)| (name.into(), value)).into())
    }

    #[test]
    fn only_ordinary_films_are_light() {
        let sound = || track("audio", "aac", (0., 0.), 0.);
        let film = |codec, size, rate| {
            light(&Value::List(vec![
                sound(),
                track("video", codec, size, rate),
            ]))
        };
        assert_eq!(film("h264", (1920., 1080.), 60.), Some(true));
        assert_eq!(film("h264", (1080., 1920.), 23.976), Some(true));
        assert_eq!(film("h264", (3840., 2160.), 24.), Some(false));
        assert_eq!(film("h264", (1920., 1080.), 120.), Some(false));
        assert_eq!(film("hevc", (1920., 1080.), 24.), Some(false));
    }

    #[test]
    fn nothing_is_said_before_there_is_a_video() {
        let mut cover = track("video", "mjpeg", (3000., 3000.), 1.);
        if let Value::Map(cover) = &mut cover {
            cover.insert("albumart".into(), Value::Flag(true));
        }
        assert_eq!(light(&Value::None), None);
        assert_eq!(light(&Value::List(vec![cover])), None);
    }
}
