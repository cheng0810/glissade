//! How one film is shown: its proportions, how far it is enlarged, and which way it is turned.
use crate::{View, glass::Area};

/// In the order of the choices in `ui/picture.slint`.
const ASPECTS: [&str; 4] = ["-1", "16:9", "4:3", "21:9"];

pub fn usual() -> View {
    View {
        aspect: 0,
        fill: false,
        zoom: 1.,
        turn: 0,
    }
}

/// Whole steps within their limits.
pub fn tidy(view: &View) -> View {
    View {
        aspect: view.aspect.clamp(0, ASPECTS.len() as i32 - 1),
        fill: view.fill,
        zoom: (view.zoom * 10.).round().clamp(5., 30.) / 10.,
        turn: view.turn.rem_euclid(4),
    }
}

/// For `films.txt`. Nothing for the usual view.
pub fn text(view: &View) -> String {
    if *view == usual() {
        return String::new();
    }
    let fill = u8::from(view.fill);
    format!("\t{} {fill} {:.1} {}", view.aspect, view.zoom, view.turn)
}

pub fn read(text: &str) -> Option<View> {
    let mut parts = text.split(' ');
    let view = View {
        aspect: parts.next()?.parse().ok()?,
        fill: parts.next()? == "1",
        zoom: parts
            .next()?
            .parse()
            .ok()
            .filter(|zoom: &f32| zoom.is_finite())?,
        turn: parts.next()?.parse().ok()?,
    };
    Some(tidy(&view))
}

pub fn options(view: &View) -> [(&'static str, String); 4] {
    [
        (
            "video-aspect-override",
            ASPECTS[view.aspect as usize].into(),
        ),
        ("panscan", u8::from(view.fill).to_string()),
        ("video-zoom", format!("{:.4}", view.zoom.log2())),
        ("video-rotate", (view.turn * 90).to_string()),
    ]
}

/// The part of `place` that the picture covers, when `fitted` is where it would be as usual.
pub fn enlarge(view: &View, place: Area, fitted: Area) -> Area {
    let cover = (place.width / fitted.width).max(place.height / fitted.height);
    let factor = if view.fill { cover } else { 1. } * view.zoom;
    let width = (fitted.width * factor).min(place.width);
    let height = (fitted.height * factor).min(place.height);
    Area {
        x: place.x + (place.width - width) / 2.,
        y: place.y + (place.height - height) / 2.,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_are_kept_and_read() {
        let view = tidy(&View {
            aspect: 2,
            fill: true,
            zoom: 1.34,
            turn: -1,
        });
        assert_eq!((view.zoom, view.turn), (1.3, 3));
        assert_eq!(read(text(&view).trim_start()), Some(view));
        assert_eq!(text(&usual()), "");
        assert_eq!(read("1 0 NaN 0"), None);
        assert_eq!(read("future"), None);
    }

    #[test]
    fn filling_leaves_no_borders() {
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let (place, fitted) = (area(0., 0., 1000., 600.), area(0., 100., 1000., 400.));
        let sizes = |view: &View| {
            let area = enlarge(view, place, fitted);
            (area.y, area.width, area.height)
        };
        assert_eq!(sizes(&usual()), (100., 1000., 400.));
        let fill = View {
            fill: true,
            ..usual()
        };
        assert_eq!(sizes(&fill), (0., 1000., 600.));
        let half = View {
            zoom: 0.5,
            ..usual()
        };
        assert_eq!(sizes(&half), (200., 500., 200.));
    }
}
