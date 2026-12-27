# Glissade 流光

A video player for Windows, and a sibling of [Glint](https://github.com/cheng0810/glint). mpv plays the video, and Rust and Slint draw the controls over it.

**This is a prototype.** Up to 0.2.9 it was called Glide.

## What works

- Opening a video by argument, drag and drop, or the file dialog
- Hardware decoding, where mpv supports it
- Play, pause, seeking, frame steps, speed, volume and full screen
- The mouse wheel for the volume, and the media keys of keyboards and headphones
- The screen stays on while a film plays
- A timeline with chapter marks, and a picture, the time and the chapter under the pointer
- A list of chapters with pictures, to go on from any of them
- Subtitles in a file beside the video or in its `Subs` folder, dropped on the window, or chosen in the menu, with their size and delay
- **Two subtitles at once**, such as Chinese with English above it. The second stays clear of the first, and a film shows both again the next time
- **Continue watching**: the start screen lists the last two unfinished films
- Continuing where a film stopped, and remembering the volume and the size of subtitles
- The previous and next video of the folder, which follows by itself at the end
- A settings panel for playing, picture, sound, subtitles, keys and the app itself, in Chinese and English
- One window for all videos, which opens where it was left
- A short hint for what a key did, such as the seconds skipped
- **Updates**: a message when a new version is out. One press downloads it, and it is installed when Glissade closes
- A right-click menu, screenshots, and keeping the window on top
- Picture adjustments for each film: proportions, filling the window, zoom and rotation, remembered for the next time
- A playlist (`L`) that shows the folder, until films are dragged into another order or added from elsewhere
- A mini window that stays above all others, with the shape of the film
- Controls in a bar below the video in a window, which never covers it and takes the colors next to it
- **Panels of glass**, with the video blurred behind them. The fast picture quality does without
- In full screen, controls on glass that rises from the lower edge. They leave after 1.2 idle seconds, and **subtitles move up** while they are shown

## Not there yet

A public release.

## Building

Windows 10 x64, with the Rust toolchain that Glint uses.

```powershell
.\fetch-mpv.ps1
.\build.cmd
.\target\release\glissade.exe "C:\Videos\film.mkv"
```

| Command | Result |
| --- | --- |
| `.\build.cmd test` | Unit tests |
| `.\build.cmd gui-test` | Plays generated videos on an isolated desktop and checks the picture. Needs Python and FFmpeg |
| `.\package.cmd` | An installer and a portable ZIP in `dist/`. Needs Inno Setup 7 and Python |
| `python package_test.py dist\0.3.0` | Installs, opens, updates and removes the package on an isolated desktop, under a name of its own |
| `python third_party_notices.py` | Writes the notices again after dependencies change |
| `python update_test.py` | After `gui-test`: updates an installed test copy from a server on this computer |
| `python media_keys_test.py` | After `gui-test`: presses the media keys through Windows. A window shows for some seconds |
| `python launch_test.py` | After `gui-test`: how long the first frame and the first picture take |

`fetch-mpv.ps1` downloads a pinned libmpv build into `.tools/mpv` and checks its hash. It needs 7-Zip or MSYS2's `bsdtar`.

## Packages

The installer is for the current user and needs no administrator. It adds Glissade to **Open with** and Default apps for the videos it plays, and never changes a default. `.ts` is left out, because those files are mostly TypeScript. Uninstalling also deletes the settings and the positions of films. The packages are unsigned.

`packaging/mpv-READ-ME.txt` names the libmpv build. Change it together with `fetch-mpv.ps1`.

## How it fits together

| File | Responsibility |
| --- | --- |
| `src/mpv.rs` | libmpv's client API, loaded from `mpv/` beside the executable |
| `src/video.rs` | mpv's render API, drawing into Slint's OpenGL framebuffer, between the bars in a window |
| `src/glass.rs`, `src/gl.rs` | The blurred video behind panels and in the bars |
| `src/preview.rs` | Timeline pictures, from a second mpv on its own thread |
| `src/still.rs` | The first picture of a film while the player still loads |
| `src/main.rs` | Player state, commands and window events |
| `src/settings.rs`, `src/keys.rs` | The choices and the keys: how they are saved, and what they mean |
| `src/panel.rs`, `ui/settings-panel.slint` | The settings panel |
| `src/lang.rs`, `lang/` | Chinese and English texts |
| `src/single.rs`, `src/window_state.rs` | One window for all videos, and its place |
| `src/folder.rs` | The videos beside the one that plays |
| `src/memory.rs` | What is kept between launches |
| `src/update.rs`, `src/web.rs` | Looking for a new version, downloading and installing it |
| `src/awake.rs` | Keeping the screen on |
| `src/media_keys.rs` | Media keys, and the title that Windows shows for them |
| `src/pictures.rs` | The folder for screenshots, `Glissade` among the user's pictures |
| `src/title_bar.rs`, `vendor/` | From Glint |
| `src/self_test.rs`, `gui_test.py` | The integration test |
| `ui/main.slint` | The window, the controls and how far subtitles move |
| `ui/context-menu.slint` | The right-click menu |
| `ui/chapters.slint` | The list of chapters |
| `ui/start.slint` | The card on the start screen |
| `ui/ribbon.slint` | The timeline, drawn as the light of the icon |
| `ui/hints.slint` | What a key did, for a moment over the video |

Slint clears the window, `BeforeRendering` lets mpv draw, and Slint then draws the controls on top. mpv can only draw from the bottom left corner, so in a window it draws into a buffer of its own that is copied above the bar. Glass starts from that buffer: `src/glass.rs` makes it small, blurs it and draws it where `panes` in `ui/main.slint` says, before Slint draws the panels. Commands to mpv never wait, because mpv may itself be waiting for the UI thread to draw.

`ui/main.slint` animates `lift`, and each step sets mpv's `sub-pos`. In ASS files, lines with a position of their own stay where they are. Subtitles that are part of the picture cannot move.

Timeline pictures come from the nearest keyframe, so they can be a few seconds off. The second mpv starts with the first one and leaves after 30 unused seconds.

`%LOCALAPPDATA%\Glissade` holds `settings.txt`, and `films.txt` with the paths and positions of the last 300 films, and whether they were seen to the end. `playlist.txt` has the paths of a playlist that was arranged. `window.txt` and `mini.txt` have the places of the window and the mini window. All are plain text, and deleting them forgets everything. `GLISSADE_DATA` names another folder.

Once a day, ten seconds after the start, Glissade asks `github.com` for the latest release. It sends nothing about the user or the films, and **Look for updates** in the settings turns it off. An installer is kept only when its hash is the one in the `SHA256SUMS.txt` of the release. The hash comes from the same place as the installer, so it finds broken downloads, not a release that someone else changed. The portable edition opens the page of the release instead. A release needs the tag `v<version>` with the files of `dist/<version>`, in a public repository. Until then Glissade finds nothing and stays silent.

HDR video is shown in SDR, because the window has an ordinary OpenGL surface.

## Shortcuts

| Key | Action |
| --- | --- |
| `Space` | Play or pause |
| Mouse wheel | Volume |
| `←` `→` | 10 seconds back or forward |
| `↑` `↓` | Volume |
| `,` `.` | One frame back or forward |
| `Page Up` `Page Down` | Previous or next video of the folder |
| `M` | Mute |
| `S` | Screenshot |
| `T` | Keep the window on top |
| `P` | Mini window, and back |
| `L` | Playlist |
| `F` `F11`, double-click | Full screen |
| `Tab`, `Enter` | Go to the next button, and press it |
| `Ctrl+O` | Open a file |
| `Ctrl+,` | Settings, where the other keys can be changed |

## License

[GPL-3.0-only](LICENSE), like Glint.
