//! Whether the desktop shows animations.
use crate::{AppWindow, Look};
use slint::ComponentHandle;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{OwnedValue, Value},
};

/// The desktop may take its time to answer, so the window does not wait for it. Without an answer
/// everything stays as it is.
pub fn follow(ui: &AppWindow) {
    let ui = ui.as_weak();
    std::thread::spawn(move || {
        if let Ok(Some(moves)) = asked() {
            let _ = ui.upgrade_in_event_loop(move |ui| ui.global::<Look>().set_moves(moves));
        }
    });
}

fn asked() -> zbus::Result<Option<bool>> {
    let settings = Proxy::new(
        &Connection::session()?,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )?;
    // `ReadOne` is missing in Ubuntu 22.04.
    let wish = ("org.gnome.desktop.interface", "enable-animations");
    let answer: OwnedValue = settings.call("Read", &wish)?;
    Ok(truth(&answer))
}

/// The answer is a value within a value.
fn truth(answer: &Value) -> Option<bool> {
    match answer {
        Value::Value(inner) => truth(inner),
        Value::Bool(on) => Some(*on),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_found_within_its_wrapping() {
        let wrapped = Value::Value(Box::new(Value::Bool(false)));
        assert_eq!(truth(&wrapped), Some(false));
        assert_eq!(truth(&Value::Bool(true)), Some(true));
        assert_eq!(truth(&Value::U32(1)), None);
    }
}
