//! Hands a video to the window that is already open, through a socket that only this user can reach.
use crate::memory;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    time::Duration,
};

/// Far longer than any path.
const LONGEST: u64 = 256 * 1024;
/// For a program that connects and says nothing.
const PATIENCE: Duration = Duration::from_secs(2);

/// One for each folder of data, such as a test uses. The name of a socket has to be short.
fn address() -> Option<PathBuf> {
    let data = memory::folder()?;
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or(data, PathBuf::from);
    Some(folder.join(format!("glissade-{:016x}.sock", hasher.finish())))
}

/// Returns whether another window took the video.
pub fn hand_over(video: &Path) -> bool {
    let (Ok(video), Some(address)) = (std::path::absolute(video), address()) else {
        return false;
    };
    send(&address, &video.to_string_lossy())
}

fn send(address: &Path, video: &str) -> bool {
    UnixStream::connect(address).is_ok_and(|mut window| window.write_all(video.as_bytes()).is_ok())
}

/// `None` while another window listens there.
fn bind(address: &Path) -> Option<UnixListener> {
    if UnixStream::connect(address).is_ok() {
        return None;
    }
    // Left by a window that did not end properly.
    let _ = std::fs::remove_file(address);
    if let Some(folder) = address.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    UnixListener::bind(address).ok()
}

/// Waits on a thread for videos from later launches.
pub fn listen(received: impl Fn(String) + Send + 'static) {
    let Some(listener) = address().and_then(|address| bind(&address)) else {
        return;
    };
    std::thread::spawn(move || serve(&listener, received));
}

fn serve(listener: &UnixListener, received: impl Fn(String)) {
    for launch in listener.incoming().flatten() {
        let _ = launch.set_read_timeout(Some(PATIENCE));
        let mut video = Vec::new();
        if launch.take(LONGEST).read_to_end(&mut video).is_ok()
            && let Ok(video) = String::from_utf8(video)
            && !video.is_empty()
        {
            received(video);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_launch_hands_its_video_over() {
        let address = std::env::temp_dir().join(format!("glissade-{}.sock", std::process::id()));
        assert!(!send(&address, "/a.mkv"));
        // What a crash leaves behind is replaced.
        drop(UnixListener::bind(&address).unwrap());
        let listener = bind(&address).unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || serve(&listener, |video| sender.send(video).unwrap()));
        // The window that listens is left alone.
        assert!(bind(&address).is_none());
        assert!(send(&address, "/山谷 清晨.mkv"));
        let video = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::remove_file(&address).unwrap();
        assert_eq!(video, "/山谷 清晨.mkv");
    }
}
