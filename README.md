# Glide 流光

A video player for Windows, and a sibling of [Glint](https://github.com/cheng0810/glint). mpv plays the video, and Rust and Slint draw the controls over it.

**This is a prototype.** The name is provisional: a discontinued GStreamer player is also called Glide.

## What works

- Opening a video by argument, drag and drop, or the file dialog
- Hardware decoding, where mpv supports it
- Play, pause, seeking, frame steps, speed, volume and full screen
- A timeline with chapter marks, and a picture, the time and the chapter under the pointer
- Subtitles in a file beside the video, dropped on the window, or chosen in the menu
- **Subtitles that move up while the controls are shown**, and back down with them

## Not there yet

A playlist, the previous and next file, remembered positions and settings, an icon, and packages.

## Building

Windows 10 x64, with the Rust toolchain that Glint uses.

```powershell
.\fetch-mpv.ps1
.\build.cmd
.\target\release\glide.exe "C:\Videos\film.mkv"
```

| Command | Result |
| --- | --- |
| `.\build.cmd test` | Unit tests |
| `.\build.cmd gui-test` | Plays generated videos on an isolated desktop and checks the picture. Needs Python and FFmpeg |

`fetch-mpv.ps1` downloads a pinned libmpv build into `.tools/mpv` and checks its hash. It needs 7-Zip or MSYS2's `bsdtar`.

## How it fits together

| File | Responsibility |
| --- | --- |
| `src/mpv.rs` | libmpv's client API, loaded from `mpv/` beside the executable |
| `src/video.rs` | mpv's render API, drawing into Slint's OpenGL framebuffer |
| `src/preview.rs` | Timeline pictures, from a second mpv on its own thread |
| `src/main.rs` | Player state, commands and window events |
| `src/title_bar.rs`, `vendor/` | From Glint |
| `src/self_test.rs`, `gui_test.py` | The integration test |
| `ui/main.slint` | The window, the controls and how far subtitles move |

Slint clears the window, `BeforeRendering` lets mpv draw, and Slint then draws the controls on top. Commands to mpv never wait, because mpv may itself be waiting for the UI thread to draw.

`ui/main.slint` animates `lift`, and each step sets mpv's `sub-pos`. In ASS files, lines with a position of their own stay where they are. Subtitles that are part of the picture cannot move.

Timeline pictures come from the nearest keyframe, so they can be a few seconds off. The second mpv starts with the first one and leaves after 30 unused seconds.

HDR video is shown in SDR, because the window has an ordinary OpenGL surface.

## Shortcuts

| Key | Action |
| --- | --- |
| `Space` | Play or pause |
| `←` `→` | 10 seconds back or forward |
| `↑` `↓` | Volume |
| `,` `.` | One frame back or forward |
| `M` | Mute |
| `F` `F11`, double-click | Full screen |
| `Ctrl+O` | Open a file |

## License

[GPL-3.0-only](LICENSE), like Glint.
