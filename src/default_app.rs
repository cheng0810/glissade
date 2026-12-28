//! Offers to make Glissade the default player while it is not. Windows leaves that choice to the
//! user, so this only looks at it and opens the page of Windows where it is made.
use crate::{AppWindow, update};
use slint::ComponentHandle;
use std::path::Path;

/// Who opens these with Glissade has made the choice. Rarer formats may well belong to another app.
const COMMON: [&str; 2] = ["mp4", "mkv"];
const PAGE: &str = "ms-settings:defaultapps";
/// The value the installer adds to `RegisteredApplications`.
const REGISTERED: &str = "Glissade.6E0C1F52";
const WINDOWS_11: u32 = 22000;
const ASSOCSTR_EXECUTABLE: u32 = 2;

#[repr(C)]
struct VersionInfo {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
}

#[link(name = "shlwapi")]
unsafe extern "system" {
    fn AssocQueryStringW(
        flags: u32,
        kind: u32,
        association: *const u16,
        verb: *const u16,
        text: *mut u16,
        length: *mut u32,
    ) -> i32;
}
#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(info: *mut VersionInfo) -> i32;
}

/// The program that a double click on a file with this extension starts.
fn opened_by(extension: &str) -> Option<String> {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (association, verb) = (wide(&format!(".{extension}")), wide("open"));
    let mut text = [0_u16; 1024];
    let mut length = text.len() as u32;
    // SAFETY: both texts end with NUL, and `length` is the size of `text`.
    let code = unsafe {
        AssocQueryStringW(
            0,
            ASSOCSTR_EXECUTABLE,
            association.as_ptr(),
            verb.as_ptr(),
            text.as_mut_ptr(),
            &mut length,
        )
    };
    let end = text.iter().position(|unit| *unit == 0).unwrap_or(0);
    (code == 0).then(|| String::from_utf16_lossy(&text[..end]))
}

fn is_default() -> bool {
    let whole = |path: &Path| path.canonicalize().ok();
    let own = std::env::current_exe().ok().and_then(|own| whole(&own));
    own.is_some()
        && COMMON
            .iter()
            .all(|extension| opened_by(extension).and_then(|path| whole(Path::new(&path))) == own)
}

fn windows_build() -> u32 {
    let mut info = VersionInfo {
        size: size_of::<VersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: `info` has the size it states.
    unsafe { RtlGetVersion(&mut info) };
    info.build
}

/// Windows 11 can go straight to Glissade. Windows 10 knows only the page itself.
fn page(build: u32) -> String {
    if build < WINDOWS_11 {
        return PAGE.into();
    }
    format!("{PAGE}?registeredAppUser={REGISTERED}")
}

pub fn install_callbacks(ui: &AppWindow) {
    // Windows does not list the portable edition.
    if !update::is_installed() {
        return;
    }
    let weak = ui.as_weak();
    ui.on_check_default_app(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_offer_default_app(!is_default());
        }
    });
    ui.on_open_default_apps(|| {
        // Windows takes a moment to open it.
        std::thread::spawn(|| update::open_page(&page(windows_build())));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_goes_to_glissade() {
        assert_eq!(page(19045), "ms-settings:defaultapps");
        assert_eq!(
            page(22631),
            "ms-settings:defaultapps?registeredAppUser=Glissade.6E0C1F52"
        );
    }

    #[test]
    fn finds_the_program_for_a_format() {
        // For what nobody opens, Windows names its own dialog.
        assert!(opened_by("txt").is_some_and(|path| path.to_lowercase().ends_with(".exe")));
        // The one that runs this test is not Glissade.
        assert!(!is_default());
    }
}
