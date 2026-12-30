//! Newer versions: looking for one, downloading it when asked, and installing it on the way out.
use crate::{
    AppWindow, Player,
    lang::{say, tr},
    memory, web, with_player,
};
use slint::{ComponentHandle, TimerMode, winit_030::WinitWindowAccessor};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RELEASES: &str = "https://github.com/cheng0810/glissade/releases";
/// Long after the film began, which matters more.
const DELAY: Duration = Duration::from_secs(if cfg!(feature = "self-test") { 1 } else { 10 });
/// How soon to see again whether there is a good moment for the message.
const RETRY: Duration = Duration::from_secs(if cfg!(feature = "self-test") { 1 } else { 3 });
/// A press this soon after the end of a download was meant for Cancel, which was in the same place.
const MEANT_CANCEL: Duration = Duration::from_secs(1);
const DAY: u64 = 24 * 60 * 60;
const LONGEST_SETUP: usize = 400 * 1024 * 1024;
const LONGEST_LIST: usize = 64 * 1024;

type Version = [u32; 3];

/// In the order of `update-state` in `ui/main.slint`.
#[derive(Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Nothing,
    Found,
    Downloading,
    Ready,
}

#[derive(Default)]
pub struct Updates {
    version: RefCell<String>,
    state: Cell<State>,
    stop: RefCell<Arc<AtomicBool>>,
    /// When the download ended.
    ended: Cell<Option<Instant>>,
    /// Open again after installing.
    again: Cell<bool>,
    /// Waits for a good moment to tell about the version.
    offer: slint::Timer,
}

#[cfg(windows)]
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        window: *mut std::ffi::c_void,
        verb: *const u16,
        file: *const u16,
        arguments: *const u16,
        folder: *const u16,
        show: i32,
    ) -> *mut std::ffi::c_void;
}

/// Three plain numbers, and nothing else. The text becomes part of a path.
fn version(text: &str) -> Option<Version> {
    let mut numbers = text.split('.').map(|part| {
        let plain = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        plain.then(|| part.parse().ok()).flatten()
    });
    let found = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(found)
}

fn is_newer(text: &str) -> bool {
    version(text) > version(env!("CARGO_PKG_VERSION"))
}

/// `None` in tests that bring no server of their own.
fn source() -> Option<String> {
    if cfg!(feature = "self-test") {
        return std::env::var("GLISSADE_TEST_RELEASES").ok();
    }
    Some(RELEASES.into())
}

/// The version of the latest release, from where its page is.
fn latest(source: &str) -> Option<String> {
    let page = web::redirect(&format!("{source}/latest"))?;
    let (_, tag) = page.rsplit_once("/tag/v")?;
    version(tag).map(|_| tag.to_owned())
}

fn setup_name(version: &str) -> String {
    format!("Glissade-{version}-windows-x64-setup.exe")
}

/// The hash of the file in the list that comes with a release.
fn listed<'a>(list: &'a str, name: &str) -> Option<&'a str> {
    list.lines()
        .filter_map(|line| line.trim_end().split_once("  "))
        .find_map(|(hash, file)| (file == name).then_some(hash))
}

fn folder() -> Option<PathBuf> {
    Some(memory::folder()?.join("update"))
}

/// Downloads the installer, and leaves it as `setup.part` only when its hash is the one in the list.
fn fetch(
    source: &str,
    version: &str,
    step: impl FnMut(f32) -> bool,
) -> Result<PathBuf, &'static str> {
    let lost = || tr("無法連線到 GitHub", "GitHub could not be reached");
    let wrong = || tr("檔案內容不符", "The file does not match its checksum");
    let from = format!("{source}/download/v{version}");
    let list = web::download(&format!("{from}/SHA256SUMS.txt"), LONGEST_LIST, |_| true)
        .ok_or_else(lost)?;
    let name = setup_name(version);
    let wanted = std::str::from_utf8(&list)
        .ok()
        .and_then(|list| listed(list, &name))
        .ok_or_else(wrong)?;
    let setup = web::download(&format!("{from}/{name}"), LONGEST_SETUP, step).ok_or_else(lost)?;
    if web::sha256(&setup).as_deref() != Some(wanted) {
        return Err(wrong());
    }
    let folder = folder().ok_or_else(unsaved)?;
    std::fs::create_dir_all(&folder).map_err(|_| unsaved())?;
    let part = folder.join("setup.part");
    std::fs::write(&part, setup).map_err(|_| unsaved())?;
    Ok(part)
}

fn unsaved() -> &'static str {
    tr("檔案無法儲存", "The file could not be saved")
}

/// Makes the download an installer to run, or removes it when it was stopped after its last byte.
fn keep(part: &Path, version: &str, stopped: bool) -> bool {
    if stopped {
        let _ = std::fs::remove_file(part);
        return false;
    }
    std::fs::rename(part, part.with_file_name(setup_name(version))).is_ok()
}

/// Whether the installer put Glissade here. The portable edition is replaced by hand.
pub fn is_installed() -> bool {
    std::env::current_exe().is_ok_and(|glissade| glissade.with_file_name("unins000.exe").exists())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// When Glissade last looked, and the version it saw.
fn read_seen(text: &str) -> Option<(u64, &str)> {
    let (time, version) = text.trim_end().split_once('\t')?;
    Some((time.parse().ok()?, version))
}

fn write_seen(version: &str) {
    if let Some(folder) = folder()
        && std::fs::create_dir_all(&folder).is_ok()
    {
        let _ = std::fs::write(folder.join("seen.txt"), format!("{}\t{version}\n", now()));
    }
}

/// Whether the message about this version was shown before. It comes only once.
fn was_announced(folder: &Path, version: &str) -> bool {
    std::fs::read_to_string(folder.join("announced.txt")).is_ok_and(|text| text.trim() == version)
}

fn mark_announced(folder: &Path, version: &str) {
    if std::fs::create_dir_all(folder).is_ok() {
        let _ = std::fs::write(folder.join("announced.txt"), format!("{version}\n"));
    }
}

/// Removes installers of all versions but this one.
fn clean(folder: &Path, version: Option<&str>) {
    let wanted = version.map(setup_name);
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if (name.ends_with("-setup.exe") || name == "setup.part")
            && Some(&*name) != wanted.as_deref()
        {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

fn just_ended(ended: Option<Instant>) -> bool {
    ended.is_some_and(|ended| ended.elapsed() < MEANT_CANCEL)
}

/// Runs after the window has closed.
#[cfg(windows)]
fn install(setup: &Path, again: Option<&str>) {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new(setup);
    command.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"]);
    if let Some(film) = again {
        command.arg("/AGAIN=1");
        if !film.is_empty() {
            // A path on Windows has no quotes. This is the form that Inno Setup reads.
            command.raw_arg(format!("\"/FILM={film}\""));
        }
    }
    let _ = command.spawn();
}

/// Only Windows has an installer, so there is nothing to run.
#[cfg(not(windows))]
fn install(_setup: &Path, _again: Option<&str>) {}

impl Player {
    fn show_update(&self, state: State) {
        self.updates.state.set(state);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_update_version(self.updates.version.borrow().as_str().into());
            ui.set_update_part(0.);
            ui.set_update_state(state as i32);
        }
    }

    fn hide_update(&self) {
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_hide_update();
        }
    }

    fn announce_update(&self, text: &str, action: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_announce_update(text.into(), action.into());
        }
    }

    /// Looks once a day. What was found or downloaded earlier is there at once.
    pub fn look_for_update(&self) {
        let Some(folder) = folder() else { return };
        let seen = std::fs::read_to_string(folder.join("seen.txt")).unwrap_or_default();
        let seen = read_seen(&seen);
        let wanted = seen.map(|seen| seen.1).filter(|version| is_newer(version));
        if self.updates.state.get() == State::Nothing {
            clean(&folder, wanted);
        }
        if !self.memory.borrow().settings.updates || self.updates.state.get() != State::Nothing {
            return;
        }
        if let Some((time, version)) = seen {
            if is_newer(version) {
                self.updates.version.replace(version.to_owned());
                let downloaded = is_installed() && folder.join(setup_name(version)).exists();
                self.show_update(if downloaded {
                    State::Ready
                } else {
                    State::Found
                });
            }
            if (time..time + DAY).contains(&now()) {
                self.offer_update();
                return;
            }
        }
        let Some(source) = source() else { return };
        std::thread::spawn(move || {
            // Without a network the next launch tries again.
            let version = latest(&source);
            if let Some(version) = &version {
                write_seen(version);
            }
            let _ = slint::invoke_from_event_loop(move || {
                with_player(|player| match version {
                    Some(version) => player.found_update(version),
                    None => player.offer_update(),
                });
            });
        });
    }

    /// The switch in the settings. Turned off, nothing of an update is left to see.
    pub fn switch_updates(&self, on: bool) {
        if on {
            self.look_for_update();
            return;
        }
        self.updates.offer.stop();
        self.updates.stop.borrow().store(true, Ordering::Relaxed);
        self.hide_update();
        self.show_update(State::Nothing);
    }

    fn found_update(&self, version: String) {
        let same = *self.updates.version.borrow() == version;
        let state = self.updates.state.get();
        if !is_newer(&version) || state == State::Downloading || (same && state == State::Ready) {
            return;
        }
        // Turned off while GitHub was asked.
        if !self.memory.borrow().settings.updates {
            return;
        }
        if !same {
            self.hide_update();
        }
        self.updates.version.replace(version);
        self.show_update(State::Found);
        self.offer_update();
    }

    /// Tells about the version now, or as soon as the message can be seen and disturbs nothing.
    fn offer_update(&self) {
        if self.try_offer() {
            return;
        }
        self.updates.offer.start(TimerMode::Repeated, RETRY, || {
            with_player(|player| {
                if player.try_offer() {
                    player.updates.offer.stop();
                }
            });
        });
    }

    /// Whether that is settled. The dot, the menu and the settings have the version all along.
    fn try_offer(&self) -> bool {
        let (Some(ui), Some(folder)) = (self.ui.upgrade(), folder()) else {
            return true;
        };
        let version = self.updates.version.borrow();
        if self.updates.state.get() != State::Found || was_announced(&folder, &version) {
            return true;
        }
        let minimized = ui
            .window()
            .with_winit_window(|window| window.is_minimized() == Some(true));
        // Never over a film that fills the screen, nor in place of another message.
        if ui.get_fullscreen()
            || ui.get_mini()
            || !ui.get_message().is_empty()
            || minimized == Some(true)
        {
            return false;
        }
        mark_announced(&folder, &version);
        let text = say!("有新版 {version}", "Version {version} is out");
        self.announce_update(&text, self.update_action());
        true
    }

    fn update_action(&self) -> &'static str {
        if is_installed() {
            tr("更新", "Update")
        } else {
            tr("下載", "Download")
        }
    }

    /// The next step: download, stop downloading, or install.
    fn go_on_with_update(&self) {
        if just_ended(self.updates.ended.take()) {
            self.cancel_late();
            return;
        }
        if self.updates.state.get() == State::Found
            && let Some(folder) = folder()
        {
            // Whoever chose it in the menu knows it already.
            mark_announced(&folder, &self.updates.version.borrow());
            self.hide_update();
        }
        match self.updates.state.get() {
            State::Nothing => {}
            State::Found if !is_installed() => open_page(&format!("{RELEASES}/latest")),
            State::Found => self.download_update(),
            State::Downloading => {
                self.updates.stop.borrow().store(true, Ordering::Relaxed);
                self.show_update(State::Found);
                self.hide_update();
            }
            State::Ready => {
                self.updates.again.set(true);
                if let Some(ui) = self.ui.upgrade() {
                    ui.invoke_close_window();
                }
            }
        }
    }

    /// Cancel was pressed just as the download ended, well or badly.
    fn cancel_late(&self) {
        if let Some(folder) = folder() {
            let _ = std::fs::remove_file(folder.join(setup_name(&self.updates.version.borrow())));
        }
        self.show_update(State::Found);
        self.hide_update();
    }

    /// As if the download had ended only now.
    #[cfg(feature = "self-test")]
    pub fn end_download_now(&self) {
        self.updates.ended.set(Some(Instant::now()));
    }

    fn download_update(&self) {
        let Some(source) = source() else { return };
        let version = self.updates.version.borrow().clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.updates.stop.replace(stop.clone());
        self.show_update(State::Downloading);
        let text = say!("正在下載 {version}", "Downloading {version}");
        self.announce_update(&text, tr("取消", "Cancel"));
        std::thread::spawn(move || {
            let mut shown = 0.;
            let done = fetch(&source, &version, |part| {
                if part - shown >= 0.01 {
                    shown = part;
                    let stop = stop.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        with_player(|player| {
                            if let Some(ui) = player.ui.upgrade()
                                && !stop.load(Ordering::Relaxed)
                            {
                                ui.set_update_part(part);
                            }
                        });
                    });
                }
                !stop.load(Ordering::Relaxed)
            });
            let _ = slint::invoke_from_event_loop(move || {
                // Stopped meanwhile, and perhaps begun again. Only this thread stops a download, so
                // none can be stopped between the question and the answer.
                let stopped = stop.load(Ordering::Relaxed);
                let done = done.and_then(|part| {
                    keep(&part, &version, stopped)
                        .then_some(())
                        .ok_or_else(unsaved)
                });
                if !stopped {
                    with_player(|player| player.update_downloaded(done));
                }
            });
        });
    }

    fn update_downloaded(&self, done: Result<(), &'static str>) {
        self.updates.ended.set(Some(Instant::now()));
        self.show_update(if done.is_ok() {
            State::Ready
        } else {
            State::Found
        });
        if let Err(reason) = done {
            self.announce_update(
                &say!(
                    "無法下載更新：{reason}",
                    "Unable to download the update: {reason}"
                ),
                tr("再試一次", "Try again"),
            );
        } else {
            let version = self.updates.version.borrow();
            self.announce_update(
                &say!(
                    "{version} 會在關閉 Glissade 時安裝",
                    "{version} is installed when Glissade closes"
                ),
                tr("立即重新啟動", "Restart now"),
            );
        }
    }

    /// Called last, when the window has closed and everything is saved.
    pub fn install_update(&self) {
        if self.updates.state.get() != State::Ready {
            return;
        }
        let again = self.updates.again.get();
        let film = again.then(|| self.path.borrow().clone());
        if let Some(folder) = folder() {
            let setup = folder.join(setup_name(&self.updates.version.borrow()));
            install(&setup, film.as_deref());
        }
    }
}

/// Opens a page of the web.
#[cfg(not(windows))]
pub fn open_page(address: &str) {
    let mut opener = std::process::Command::new("xdg-open");
    crate::fonts::leave_shapes(&mut opener);
    if let Ok(mut opener) = opener.arg(address).spawn() {
        // Nothing of it is left behind once it has ended.
        std::thread::spawn(move || opener.wait());
    }
}

/// Opens a page of the web, or of the settings of Windows.
#[cfg(windows)]
pub fn open_page(address: &str) {
    // Tests open nothing that the user would see.
    if cfg!(feature = "self-test") {
        return;
    }
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (verb, page) = (wide("open"), wide(address));
    let none = std::ptr::null();
    // SAFETY: both texts end with NUL and outlive the call.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            page.as_ptr(),
            none,
            none,
            1,
        )
    };
}

pub fn install_callbacks(ui: &AppWindow, player: &Rc<Player>) {
    ui.set_update_by_hand(!is_installed());
    let own = player.clone();
    ui.on_go_on_with_update(move || own.go_on_with_update());
    slint::Timer::single_shot(DELAY, || with_player(|player| player.look_for_update()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_three_plain_numbers() {
        assert_eq!(version("0.10.2"), Some([0, 10, 2]));
        assert!(version("0.10.2") > version("0.9.9"));
        for text in ["", "1.2", "1.2.3.4", "1.2.3-rc", "1.+2.3", "1.2.3/.."] {
            assert_eq!(version(text), None, "{text}");
        }
    }

    #[test]
    fn hashes_belong_to_their_file() {
        let list = "aa  Glissade-1.0.0-windows-x64-portable.zip\r\nbb  Glissade-1.0.0-windows-x64-setup.exe\r\n";
        assert_eq!(listed(list, &setup_name("1.0.0")), Some("bb"));
        assert_eq!(listed(list, &setup_name("1.0.1")), None);
    }

    #[test]
    fn old_installers_are_removed() {
        let folder = std::env::temp_dir().join(format!("glissade-clean-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in [
            &setup_name("1.0.0"),
            &setup_name("1.1.0"),
            "setup.part",
            "seen.txt",
        ] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        clean(&folder, Some("1.1.0"));
        let left = std::fs::read_dir(&folder).unwrap().count();
        let kept = folder.join(setup_name("1.1.0")).exists() && folder.join("seen.txt").exists();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(kept && left == 2);
    }

    #[test]
    fn a_stopped_download_leaves_no_installer() {
        let folder = std::env::temp_dir().join(format!("glissade-stop-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (part, setup) = (folder.join("setup.part"), folder.join(setup_name("1.5.0")));
        std::fs::write(&part, "new").unwrap();
        let stopped = keep(&part, "1.5.0", true);
        let left = part.exists() || setup.exists();
        std::fs::write(&part, "new").unwrap();
        let kept = keep(&part, "1.5.0", false);
        let ready = !part.exists() && setup.exists();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!stopped && !left && kept && ready);
    }

    #[test]
    fn only_a_press_right_after_the_end_is_a_cancel() {
        assert!(just_ended(Some(Instant::now())));
        assert!(!just_ended(Instant::now().checked_sub(MEANT_CANCEL)));
        assert!(!just_ended(None));
    }

    #[test]
    fn every_version_is_announced_once() {
        let folder = std::env::temp_dir().join(format!("glissade-news-{}", std::process::id()));
        assert!(!was_announced(&folder, "1.5.0"));
        mark_announced(&folder, "1.5.0");
        let same = was_announced(&folder, "1.5.0");
        let next = was_announced(&folder, "1.5.1");
        mark_announced(&folder, "1.5.1");
        let later = was_announced(&folder, "1.5.1");
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(same && !next && later);
    }

    #[test]
    fn what_was_seen_is_read_again() {
        assert_eq!(read_seen("12\t1.2.3\n"), Some((12, "1.2.3")));
        assert_eq!(read_seen(""), None);
    }
}
