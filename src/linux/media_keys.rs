//! The media keys of keyboards and headphones, and what the desktop shows about the film. Desktops
//! find players by MPRIS, and give the keys to the one that played last.
use crate::title_bar;
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
};
use zbus::{
    block_on,
    blocking::{Connection, connection},
    interface,
    zvariant::{ObjectPath, Value},
};

const PLACE: &str = "/org/mpris/MediaPlayer2";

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

struct Program;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Program {
    fn raise(&self) {}
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Glissade"
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "glissade"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    shown: Shown,
    pressed: Mutex<Box<dyn Fn(Press) + Send>>,
}

impl Player {
    fn press(&self, press: Press) {
        if let Ok(pressed) = self.pressed.lock() {
            pressed(press);
        }
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play(&self) {
        self.press(Press::Play);
    }
    fn pause(&self) {
        self.press(Press::Pause);
    }
    /// Stopping keeps the place too.
    fn stop(&self) {
        self.press(Press::Pause);
    }
    fn play_pause(&self) {
        self.press(if self.shown.playing {
            Press::Pause
        } else {
            Press::Play
        });
    }
    fn next(&self) {
        self.press(Press::Next);
    }
    fn previous(&self) {
        self.press(Press::Previous);
    }
    fn seek(&self, _offset: i64) {}
    fn set_position(&self, _track: ObjectPath<'_>, _position: i64) {}
    fn open_uri(&self, _uri: &str) {}
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        if self.shown.playing {
            "Playing"
        } else {
            "Paused"
        }
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'static>> {
        let track = ObjectPath::from_static_str_unchecked("/io/github/cheng0810/glissade/film");
        HashMap::from([
            ("mpris:trackid".into(), track.into()),
            ("xesam:title".into(), self.shown.title.clone().into()),
        ])
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.shown.next
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.shown.previous
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        0
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.
    }
}

/// Lasts as long as the thread that speaks to the desktop, which may take its time to answer.
pub struct MediaKeys(Sender<Shown>);

impl MediaKeys {
    /// `pressed` is called on another thread.
    pub fn new(
        _window: title_bar::Handle,
        pressed: impl Fn(Press) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (sender, receiver) = channel();
        std::thread::Builder::new().spawn(move || {
            // Glissade works without them.
            let _ = tell(&receiver, Box::new(pressed));
        })?;
        Ok(Self(sender))
    }

    pub fn show(&mut self, shown: Shown) -> Result<(), std::sync::mpsc::SendError<Shown>> {
        self.0.send(shown)
    }
}

fn tell(news: &Receiver<Shown>, pressed: Box<dyn Fn(Press) + Send>) -> zbus::Result<()> {
    // Desktops look at a player once, when its name appears.
    let Ok(shown) = news.recv() else {
        return Ok(());
    };
    let player = Player {
        shown,
        pressed: Mutex::new(pressed),
    };
    let connection: Connection = connection::Builder::session()?
        .serve_at(PLACE, Program)?
        .serve_at(PLACE, player)?
        // Every window has its own.
        .name(format!(
            "org.mpris.MediaPlayer2.glissade.instance{}",
            std::process::id()
        ))?
        .build()?;
    let player = connection.object_server().interface::<_, Player>(PLACE)?;
    for shown in news {
        let mut player_now = player.get_mut();
        let before = std::mem::replace(&mut player_now.shown, shown);
        let (now, desktop) = (&*player_now, player.signal_emitter());
        block_on(async {
            if now.shown.title != before.title {
                now.metadata_changed(desktop).await?;
            }
            if now.shown.playing != before.playing {
                now.playback_status_changed(desktop).await?;
            }
            if now.shown.next != before.next {
                now.can_go_next_changed(desktop).await?;
            }
            if now.shown.previous != before.previous {
                now.can_go_previous_changed(desktop).await?;
            }
            zbus::Result::Ok(())
        })?;
    }
    Ok(())
}
