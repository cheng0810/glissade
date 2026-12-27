//! The media keys of keyboards and headphones, and what Windows shows beside the volume.
use crate::title_bar;
use windows::{
    Foundation::TypedEventHandler,
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
    },
    Win32::{Foundation::HWND, System::WinRT::ISystemMediaTransportControlsInterop},
    core::{HSTRING, Ref, Result, factory},
};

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

pub struct MediaKeys {
    controls: SystemMediaTransportControls,
    shown: Shown,
}

impl MediaKeys {
    /// `pressed` is called on a thread of Windows'.
    pub fn new(
        window: title_bar::Handle,
        pressed: impl Fn(Press) + Send + 'static,
    ) -> Result<Self> {
        let source =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: the window belongs to this process and outlives the controls.
        let controls: SystemMediaTransportControls = unsafe { source.GetForWindow(HWND(window)) }?;
        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        controls.ButtonPressed(&TypedEventHandler::new(move |_, press: Ref<Pressed>| {
            let press = match press.ok()?.Button()? {
                Button::Play => Press::Play,
                // Stopping keeps the place too.
                Button::Pause | Button::Stop => Press::Pause,
                Button::Next => Press::Next,
                Button::Previous => Press::Previous,
                _ => return Ok(()),
            };
            pressed(press);
            Ok(())
        }))?;
        Ok(Self {
            controls,
            shown: Shown::default(),
        })
    }

    pub fn show(&mut self, shown: Shown) -> Result<()> {
        if shown == self.shown {
            return Ok(());
        }
        let controls = &self.controls;
        controls.SetIsNextEnabled(shown.next)?;
        controls.SetIsPreviousEnabled(shown.previous)?;
        controls.SetPlaybackStatus(if shown.playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })?;
        if shown.title != self.shown.title {
            let display = controls.DisplayUpdater()?;
            display.SetType(MediaPlaybackType::Video)?;
            display
                .VideoProperties()?
                .SetTitle(&HSTRING::from(&shown.title))?;
            display.Update()?;
        }
        self.shown = shown;
        Ok(())
    }
}

impl Drop for MediaKeys {
    fn drop(&mut self) {
        let _ = self.controls.SetIsEnabled(false);
    }
}
