//! Hands a video to the window that is already open, through a socket that only this user can reach.
use crate::memory;
use std::{
    fs::File,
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

/// Waits until no other window listens there. The system gives the lock on when that one ends,
/// however it ends. It lasts as long as the file that is returned.
fn bind(address: &Path) -> Option<(UnixListener, File)> {
    if let Some(folder) = address.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let lock = File::create(address.with_extension("lock")).ok()?;
    lock.lock().ok()?;
    // Left by the window before.
    let _ = std::fs::remove_file(address);
    Some((UnixListener::bind(address).ok()?, lock))
}

/// Waits on a thread for videos from later launches.
pub fn listen(received: impl Fn(String) + Send + 'static) {
    let Some(address) = address() else { return };
    std::thread::spawn(move || {
        if let Some((listener, _lock)) = bind(&address) {
            serve(&listener, received);
        }
    });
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
        let (first, lock) = bind(&address).unwrap();
        // A second window waits, and leaves the first one alone.
        let (sender, receiver) = std::sync::mpsc::channel();
        let theirs = address.clone();
        std::thread::spawn(move || {
            let (listener, _lock) = bind(&theirs).unwrap();
            sender.send(String::new()).unwrap();
            serve(&listener, |video| sender.send(video).unwrap());
        });
        assert!(receiver.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(send(&address, "/first.mkv"));
        let mut video = String::new();
        first
            .accept()
            .unwrap()
            .0
            .read_to_string(&mut video)
            .unwrap();
        assert_eq!(video, "/first.mkv");
        // The first one closes, and the second takes its place.
        drop((first, lock));
        let next = || receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(next(), "");
        assert!(send(&address, "/山谷 清晨.mkv"));
        assert_eq!(next(), "/山谷 清晨.mkv");
        for file in [address.with_extension("lock"), address] {
            std::fs::remove_file(file).unwrap();
        }
    }
}
