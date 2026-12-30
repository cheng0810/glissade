//! Keeps the screen on and the computer awake while a film plays. mpv leaves this to whoever
//! owns the window.
use std::{
    cell::{Cell, OnceCell},
    sync::mpsc::{Receiver, Sender, channel},
};
use zbus::blocking::{Connection, Proxy};

/// The desktop is asked on a thread, because it may take its time to answer. It forgets the wish
/// when Glissade ends.
#[derive(Default)]
pub struct Awake {
    kept: Cell<bool>,
    wishes: OnceCell<Sender<bool>>,
}

impl Awake {
    pub fn keep(&self, awake: bool) {
        if self.kept.replace(awake) != awake {
            let wishes = self.wishes.get_or_init(|| {
                let (sender, receiver) = channel();
                std::thread::spawn(move || {
                    if let Ok(connection) = Connection::session() {
                        // Glissade works without it.
                        let _ = pass_on(&connection, &receiver);
                    }
                });
                sender
            });
            let _ = wishes.send(awake);
        }
    }
}

fn pass_on(connection: &Connection, wishes: &Receiver<bool>) -> zbus::Result<()> {
    let name = "org.freedesktop.ScreenSaver";
    let desktop = Proxy::new(connection, name, "/org/freedesktop/ScreenSaver", name)?;
    let mut held: Option<u32> = None;
    for awake in wishes {
        if let Some(wish) = held.take() {
            // One that has started again since does not know it.
            let _ = desktop.call_method("UnInhibit", &wish);
        }
        if awake {
            held = desktop
                .call("Inhibit", &("Glissade", "A film is playing"))
                .ok();
        }
    }
    Ok(())
}
