//! What winit does not tell about the X11 desktop, or only once it runs.
use crate::mini::Rect;
use x11rb::{
    connection::Connection,
    properties::{AspectRatio, WmSizeHints},
    protocol::{
        randr::ConnectionExt as _,
        xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode},
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

thread_local! {
    static DESKTOP: Option<(RustConnection, u32)> = {
        let connected = x11rb::connect(None).ok();
        connected.map(|(connection, screen)| {
            let root = connection.setup().roots[screen].root;
            (connection, root)
        })
    };
}

fn ask<T>(question: impl FnOnce(&RustConnection, u32) -> Option<T>) -> Option<T> {
    DESKTOP.with(|desktop| {
        let (connection, root) = desktop.as_ref()?;
        question(connection, *root)
    })
}

/// Where the pointer is on the screen.
pub fn cursor() -> Option<(i32, i32)> {
    ask(|connection, root| {
        let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
        Some((pointer.root_x.into(), pointer.root_y.into()))
    })
}

fn monitors() -> Vec<Rect> {
    let found = ask(|connection, root| {
        let answer = connection.randr_get_monitors(root, true).ok()?.reply();
        let place = |monitor: &x11rb::protocol::randr::MonitorInfo| Rect {
            left: monitor.x.into(),
            top: monitor.y.into(),
            right: i32::from(monitor.x) + i32::from(monitor.width),
            bottom: i32::from(monitor.y) + i32::from(monitor.height),
        };
        Some(answer.ok()?.monitors.iter().map(place).collect())
    });
    found.unwrap_or_default()
}

fn holds(place: &Rect, (x, y): (i32, i32)) -> bool {
    (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)
}

pub fn on_screen(point: (i32, i32)) -> bool {
    monitors().iter().any(|monitor| holds(monitor, point))
}

/// What the panels leave of all monitors together.
fn without_panels() -> Option<Rect> {
    ask(|connection, root| {
        let name = b"_NET_WORKAREA";
        let atom = connection.intern_atom(true, name).ok()?.reply().ok()?.atom;
        let answer = connection
            .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 4)
            .ok()?
            .reply()
            .ok()?;
        let parts: Vec<_> = answer.value32()?.map(|part| part as i32).collect();
        let &[x, y, width, height] = &parts[..] else {
            return None;
        };
        Some(Rect {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        })
    })
}

/// What the panels leave of the monitor at this point, or of the nearest one.
pub fn work_area(point: (i32, i32)) -> Option<Rect> {
    nearest(&monitors(), point).map(|monitor| match without_panels() {
        Some(work) => common(monitor, work),
        None => monitor,
    })
}

fn nearest(monitors: &[Rect], (x, y): (i32, i32)) -> Option<Rect> {
    let outside = |from: i32, at: i32, to: i32| i64::from((from - at).max(at - (to - 1)).max(0));
    let distance = |place: &&Rect| {
        outside(place.left, x, place.right).pow(2) + outside(place.top, y, place.bottom).pow(2)
    };
    monitors.iter().min_by_key(distance).copied()
}

/// The part that both have, or all of the first when there is none.
fn common(first: Rect, second: Rect) -> Rect {
    let both = Rect {
        left: first.left.max(second.left),
        top: first.top.max(second.top),
        right: first.right.min(second.right),
        bottom: first.bottom.min(second.bottom),
    };
    if both.left < both.right && both.top < both.bottom {
        both
    } else {
        first
    }
}

/// Lets a window that is not on the screen yet open maximized. What winit asks for then is lost,
/// because window managers only listen to that once they know the window.
pub fn open_maximized(window: u32) {
    let _ = ask(|connection, _| {
        let atom = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
        let sides = [
            atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")?,
            atom(b"_NET_WM_STATE_MAXIMIZED_VERT")?,
        ];
        let state = atom(b"_NET_WM_STATE")?;
        connection
            .change_property32(PropMode::APPEND, window, state, AtomEnum::ATOM, &sides)
            .ok()?
            .check()
            .ok()
    });
}

/// Window managers keep a window to these proportions while an edge is dragged.
pub fn keep_proportions(window: u32, size: Option<(i32, i32)>) {
    let _ = ask(|connection, _| {
        let name = AtomEnum::WM_NORMAL_HINTS;
        let known = WmSizeHints::get(connection, window, name).ok()?.reply();
        let mut hints = known.ok()?.unwrap_or_default();
        hints.aspect = size.map(|(width, height)| {
            let ratio = AspectRatio::new(width, height);
            (ratio, ratio)
        });
        let set = hints.set(connection, window, name).ok()?;
        set.check().ok()
    });
}

/// Asks the window manager for its menu of this window, below the pointer.
pub fn show_window_menu(window: u32) {
    let _ = ask(|connection, root| {
        let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
        let name = b"_GTK_SHOW_WINDOW_MENU";
        let kind = connection.intern_atom(false, name).ok()?.reply().ok()?.atom;
        // Every X server gives its first pointer the number 2.
        let place = [2, pointer.root_x as u32, pointer.root_y as u32, 0, 0];
        let message = ClientMessageEvent::new(32, window, kind, place);
        let listeners = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let sent = connection.send_event(false, root, listeners, message);
        sent.ok()?.check().ok()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_point_beside_all_monitors_belongs_to_the_nearest() {
        let both = [rect(0, 0, 1920, 1080), rect(1920, 0, 4480, 1440)];
        assert_eq!(nearest(&both, (100, 100)), Some(both[0]));
        assert_eq!(nearest(&both, (1920, 100)), Some(both[1]));
        assert_eq!(nearest(&both, (100, 5000)), Some(both[0]));
        assert_eq!(nearest(&[], (0, 0)), None);
    }

    #[test]
    fn panels_are_left_out() {
        let monitor = rect(0, 0, 1920, 1080);
        let work = rect(70, 27, 4480, 1440);
        assert_eq!(common(monitor, work), rect(70, 27, 1920, 1080));
        assert_eq!(common(monitor, rect(5000, 0, 6000, 100)), monitor);
    }
}
