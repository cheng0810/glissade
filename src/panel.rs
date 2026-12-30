//! What the settings panel does: applying a choice at once, keys, sound devices and folders.
use crate::{
    AppWindow, KeyRow, Look, Player,
    keys::Keys,
    lang,
    lang::{say, tr},
    mpv::Value,
    pictures, refill, settings,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
#[cfg(windows)]
use std::ffi::c_void;
use std::{
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
    rc::Rc,
};

const DEFAULT_DEVICE: &str = "auto";
/// PipeWire answers to this name too.
const SOUND: &str = if cfg!(windows) { "wasapi/" } else { "pulse/" };

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, given: u32, value: *mut c_void, change: u32) -> i32;
}

/// Shows animations only while they are on in the settings of Windows.
#[cfg(windows)]
pub fn follow_moves(ui: &AppWindow) {
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut on = 1_i32;
    // SAFETY: this action writes a BOOL to `value`, and nothing when it fails.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    ui.global::<Look>().set_moves(on != 0);
}
#[cfg(target_os = "linux")]
pub use crate::motion::follow as follow_moves;

impl Player {
    /// Shows what was saved. mpv has got the same choices as options already.
    pub fn show_settings(&self, ui: &AppWindow) {
        ui.set_settings(self.memory.borrow().settings.clone());
        ui.set_version(env!("CARGO_PKG_VERSION").into());
        self.show_look(ui);
        self.show_keys(ui);
        self.show_devices(ui);
        self.show_pictures_folder(ui);
    }

    /// The fast picture does without glass.
    fn show_look(&self, ui: &AppWindow) {
        let quality = self.memory.borrow().settings.quality;
        ui.global::<Look>().set_wanted(quality != 0);
    }

    fn apply_settings(&self, ui: &AppWindow) {
        let new = ui.get_settings();
        let old = std::mem::replace(&mut self.memory.borrow_mut().settings, new.clone());
        let changes = settings::options(&old)
            .into_iter()
            .zip(settings::options(&new));
        for (_, (name, value)) in changes.filter(|(old, new)| old != new) {
            // Not before mpv can draw what the graphics card decodes.
            if name == "hwdec" && self.quick.get() == Some(true) {
                continue;
            }
            self.mpv.set(name, &value);
        }
        self.show_look(ui);
        if old.resume != new.resume {
            self.show_unfinished(ui);
        }
        if old.boost && !new.boost && ui.get_volume() > 100. {
            self.mpv.set("volume", "100");
        }
        if old.language != new.language {
            lang::choose(new.language);
            self.show_keys(ui);
            self.show_devices(ui);
        }
        if old.updates != new.updates {
            self.switch_updates(new.updates);
        }
    }

    fn show_keys(&self, ui: &AppWindow) {
        let rows = self.memory.borrow().keys.rows();
        let rows: Vec<_> = rows
            .into_iter()
            .map(|(label, key)| KeyRow {
                label: label.into(),
                key: key.into(),
            })
            .collect();
        ui.set_key_rows(refill(ui.get_key_rows(), rows));
    }

    /// Asks mpv for the sound devices, which takes a moment, so not before it is needed.
    pub fn find_devices(&self) {
        if !self.devices_asked.replace(true) {
            self.mpv.observe("audio-device-list");
        }
    }

    pub fn devices_found(&self, ui: &AppWindow, list: &Value) {
        let found = list.list().iter().filter_map(|device| {
            let name = device.get("name").text()?;
            let label = device.get("description").text().unwrap_or(name);
            // Other drivers list the same devices once more.
            name.starts_with(SOUND)
                .then(|| (name.to_owned(), label.to_owned()))
        });
        self.devices.replace(found.collect());
        self.show_devices(ui);
        // One that is unplugged would leave the video silent. The choice stays for its return.
        let chosen = self.memory.borrow().settings.device.clone();
        let present = self
            .devices
            .borrow()
            .iter()
            .any(|(name, _)| *name == *chosen);
        let device = if present { &*chosen } else { DEFAULT_DEVICE };
        self.mpv.set("audio-device", device);
    }

    fn show_devices(&self, ui: &AppWindow) {
        let devices = self.devices.borrow();
        let chosen = &self.memory.borrow().settings.device;
        let index = devices.iter().position(|(name, _)| **name == **chosen);
        ui.set_device_index(index.map_or(0, |index| index as i32 + 1));
        let labels = devices.iter().map(|(_, label)| label.as_str());
        let labels: Vec<SharedString> = std::iter::once(tr("系統預設", "System default"))
            .chain(labels)
            .map(Into::into)
            .collect();
        ui.set_devices(ModelRc::new(VecModel::from(labels)));
    }

    /// Where screenshots go.
    pub fn pictures_folder(&self) -> Option<PathBuf> {
        let chosen = &self.memory.borrow().settings.pictures;
        if chosen.is_empty() {
            pictures::folder()
        } else {
            Some(PathBuf::from(&**chosen))
        }
    }

    fn show_pictures_folder(&self, ui: &AppWindow) {
        let folder = self.pictures_folder().unwrap_or_default();
        ui.set_pictures_text(short(&folder).into());
    }
}

/// The last two parts of a folder, which is enough to recognize it.
pub fn short(folder: &Path) -> String {
    let parts: Vec<_> = folder
        .iter()
        .map(|part| part.to_string_lossy())
        .filter(|part| part != MAIN_SEPARATOR_STR)
        .collect();
    parts[parts.len().saturating_sub(2)..].join(MAIN_SEPARATOR_STR)
}

pub fn install(ui: &AppWindow, player: &Rc<Player>) {
    macro_rules! on {
        ($setter:ident, |$player:ident, $ui:ident $(, $argument:ident)*| $body:expr) => {{
            let $player = player.clone();
            ui.$setter(move |$($argument),*| {
                let Some($ui) = $player.ui.upgrade() else { return Default::default() };
                $body
            });
        }};
    }
    on!(on_apply_settings, |player, ui| player.apply_settings(&ui));
    on!(on_find_devices, |player, _ui| player.find_devices());
    on!(on_choose_device, |player, ui, index| {
        let device = match usize::try_from(index - 1) {
            Ok(index) => player
                .devices
                .borrow()
                .get(index)
                .map(|(name, _)| name.clone()),
            Err(_) => None,
        };
        let mut settings = ui.get_settings();
        settings.device = device.as_deref().unwrap_or(DEFAULT_DEVICE).into();
        ui.set_settings(settings);
        player.apply_settings(&ui);
        player.show_devices(&ui);
    });
    on!(on_action_of, |player, _ui, text| {
        let action = player.memory.borrow().keys.action(&text);
        action.map_or(-1, |action| action as i32)
    });
    on!(on_assign_key, |player, ui, action, text| {
        let taken = usize::try_from(action)
            .is_ok_and(|action| player.memory.borrow_mut().keys.assign(action, &text));
        player.show_keys(&ui);
        taken
    });
    on!(on_reset_keys, |player, ui| {
        player.memory.borrow_mut().keys = Keys::default();
        player.show_keys(&ui);
    });
    on!(on_choose_pictures, |player, ui| {
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = player.pictures_folder().filter(|folder| folder.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        crate::choose(
            &ui,
            dialog,
            rfd::FileDialog::pick_folder,
            |player, folder| {
                let Some(ui) = player.ui.upgrade() else {
                    return;
                };
                let mut settings = ui.get_settings();
                settings.pictures = folder.to_string_lossy().as_ref().into();
                ui.set_settings(settings);
                player.apply_settings(&ui);
                player.show_pictures_folder(&ui);
            },
        );
    });
    on!(on_forget_films, |player, ui| {
        // The film that plays now is not written down again either.
        player.forgotten.set(player.file.get());
        let mut memory = player.memory.borrow_mut();
        memory.forget_films();
        memory.save();
        drop(memory);
        player.show_unfinished(&ui);
        ui.invoke_announce(
            say!("播放紀錄已清除", "The play history is cleared").into(),
            SharedString::new(),
        );
    });
    // Holding the key for going forward plays faster until it is released.
    on!(on_hurry, |player, ui, on| {
        if on {
            let speed = f64::from(ui.get_speed());
            player.usual_speed.set(speed);
            let fast = player.memory.borrow().settings.hold;
            player.mpv.set("speed", &fast.to_string());
        } else {
            player
                .mpv
                .set("speed", &player.usual_speed.get().to_string());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn folders_are_shortened_to_their_end() {
        assert_eq!(
            short(Path::new("C:\\Users\\a\\Pictures\\Glissade")),
            "Pictures\\Glissade"
        );
        assert_eq!(short(Path::new("D:\\")), "D:");
    }

    #[cfg(not(windows))]
    #[test]
    fn folders_are_shortened_to_their_end() {
        assert_eq!(short(Path::new("/home/a/圖片/Glissade")), "圖片/Glissade");
        assert_eq!(short(Path::new("/data")), "data");
    }
}
