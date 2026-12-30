# Development

Glissade targets Windows x64 and is developed on Windows 10 with Rust 1.99.1 and the GNU toolchain. mpv plays the video, and Slint 1.18.1 with winit and FemtoVG/OpenGL draws the controls over it.

## Set up a checkout

Install [Rust](https://rust-lang.org/tools/install/) with the GNU toolchain, and a matching MinGW-w64 whose `windres` and `ar` are on PATH for the icon of the executable. The tests need Python 3.9 or newer, and FFmpeg on PATH to generate their videos.

```powershell
git clone https://github.com/cheng0810/glissade.git
cd glissade
.\fetch-mpv.ps1
.\build.cmd
.\target\release\glissade.exe "C:\Videos\film.mkv"
```

`fetch-mpv.ps1` downloads a pinned libmpv build into `.tools/mpv` and checks its hash. It needs 7-Zip or MSYS2's `bsdtar`. The build copies `libmpv-2.dll` into `target/release/mpv`, where Glissade loads it. To change the version, see [Windows packages](packaging.md#the-libmpv-build).

The wrappers use the installed Rust toolchain. A portable one in `.tools/rust` is used instead when it exists. Git ignores that folder.

## Linux

The Linux edition is being ported and has no packages yet. [Linux](linux.md) has its own rules, what it does differently and what is missing. It is an X11 program, which Wayland desktops run through Xwayland. It needs Rust, a C compiler, and Docker with BuildKit for libmpv, because the one in Ubuntu 24.04 is too old for some options.

```sh
./fetch-mpv.sh
cargo build --release --locked
./target/release/glissade film.mkv
```

`packaging/linux/install.sh` puts the release build into `~/.local` and the menu, and `packaging/linux/install.sh --remove` takes it out again.

`fetch-mpv.sh` builds the same mpv and FFmpeg commits as the Windows library, in `packaging/linux/mpv.Dockerfile`. `JOBS` sets how many compilers run in each of its parallel stages. `cargo test --locked` runs the unit tests, and `python3 drag_test.py` checks clicks after the window was dragged, full screen, the proportions of the small window, and restoring the window. `python3 desktop_test.py` checks the media keys, that the screen stays on, opening maximized, the menu of the window, a file held over it, the setting for animations, the news of a version, and becoming the default player, on a message bus and in a home of its own. The other scripts here are for Windows. [Review findings](reviews/pending.md) lists known defects.

The icons come from `assets/linux/glissade-icons.ttf`, registered under the name of the Windows font. A test fails when `ui/` uses an icon that it lacks; add it to `assets/linux/icons.py`.

The letters are Inter 4.1, from `assets/linux/inter`, where `assets/linux/inter.py` gave all digits one width, because the interface leaves a time the room of another, and took away what draws `->` as an arrow. The build puts them into `fonts` beside the program. The interface knows it by the name of the Windows font, and mpv gets the folder for subtitles. Fontconfig is told to prefer the Taiwanese shapes of Chinese characters.

A module that differs as a whole is in `src/linux/`, and `src/main.rs` chooses it. Smaller differences are beside each other in one file. Saved files are in `~/.config/glissade`.

A new version is found with curl or wget, and its page opens in the browser: nothing installs itself. The button for the default player uses `xdg-mime`, and only shows when Glissade is in the menu.

## Commands

Run them from the root of the repository.

| Command | Result |
| --- | --- |
| `.\build.cmd` | Builds `target/release/glissade.exe` |
| `.\build.cmd test` | Unit tests |
| `.\build.cmd check` | Checks the types only |
| `.\build.cmd fmt-check` | Checks the formatting of the Rust source |
| `.\build.cmd gui-test` | Plays generated videos on an isolated desktop and checks the picture. Needs Python and FFmpeg |
| `.\build.cmd test -Release`, `.\build.cmd gui-test -Release` | The same tests with the settings of a release |
| `.\package.cmd` | An installer and a portable ZIP in `dist/`. Needs Inno Setup 7 and Python |
| `python package_test.py dist\1.1.0` | Installs, opens, updates and removes the package on an isolated desktop, under a name of its own |
| `python third_party_notices.py` | Writes the notices again after dependencies change |
| `python update_test.py` | After `gui-test`: updates an installed test copy from a server on this computer |
| `python media_keys_test.py` | After `gui-test`: presses the media keys through Windows. A window shows for some seconds |
| `python launch_test.py` | After `gui-test -Release`: how long the first frame and the first picture take |
| `python release_launch_test.py baseline.exe target/release/glissade.exe` | Measures two release builds on the visible Windows desktop. Needs Python and FFmpeg |
| `python list_test.py` | After `gui-test -Release`: how long the playlist takes with 1,000 films |

Everyday tests use the `quick` profile, which compiles in parts and keeps what did not change. The release settings are for `build.cmd`, for the tests before a release and for measuring speed. Never ship or time a quick build.

`gui-test` has a target folder of its own, `target/self-test`, so it never replaces the usual program. Its videos, pictures and reports are in `test-output`. `package_test.py` leaves its evidence in `target/package-test`.

## How it fits together

| File | Responsibility |
| --- | --- |
| `src/mpv.rs` | libmpv's client API, loaded from `mpv/` beside the executable |
| `src/video.rs` | mpv's render API, drawing into Slint's OpenGL framebuffer, between the bars in a window |
| `src/view.rs`, `ui/picture.slint` | How one film is shown: proportions, size and rotation |
| `src/glass.rs`, `src/gl.rs` | The blurred video behind panels and in the bars |
| `src/preview.rs` | Timeline pictures, from a second mpv on its own thread |
| `src/subtitles.rs` | What subtitles are called, their order in the menu, and the place of a second one |
| `src/default_app.rs` | Whether Glissade is the default player, read when the settings open or the window becomes active with them open. Glissade never changes it in Windows, and in Linux only when its button is pressed |
| `ui/tools.slint` | What the bar shows for repeating a part and for single frames |
| `src/jump.rs` | Jumps by digit and on the timeline, and the way back from them |
| `src/repeat.rs` | The part of a film that repeats, and its marks |
| `src/still.rs` | The first picture of a film while the player still loads |
| `src/curtain.rs` | The window that shows it before OpenGL is ready |
| `src/decoder.rs` | Which films the processor decodes so that they start sooner |
| `src/main.rs` | Player state, commands and window events |
| `src/settings.rs`, `src/keys.rs` | The choices and the keys: how they are saved, and what they mean |
| `src/panel.rs`, `ui/settings-panel.slint` | The settings panel |
| `src/lang.rs`, `lang/` | Chinese and English texts |
| `src/single.rs`, `src/window_state.rs` | One window for all videos, and its place |
| `src/folder.rs` | The videos beside the one that plays |
| `src/playlist.rs`, `ui/film-list.slint` | The playlist |
| `src/mini.rs`, `ui/mini.slint` | The mini window |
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

[Design](design.md) says how all of it looks, and why.

### Drawing

Slint clears the window, `BeforeRendering` lets mpv draw, and Slint then draws the controls on top. mpv can only draw from the bottom left corner, so in a window it draws into a buffer of its own that is copied above the bar. Glass starts from that buffer: `src/glass.rs` makes it small, blurs it and draws it where `panes` in `ui/main.slint` says, before Slint draws the panels. Commands to mpv never wait, because mpv may itself be waiting for the UI thread to draw.

HDR video is shown in SDR, because the window has an ordinary OpenGL surface.

### Subtitles

`ui/main.slint` animates `lift`, and each step sets mpv's `sub-pos`. In ASS files, lines with a position of their own stay where they are. Subtitles that are part of the picture cannot move.

### Timeline pictures

They come from the nearest keyframe, so they can be a few seconds off. The second mpv starts with the first one and leaves after 30 unused seconds.

### Playlist

A row is made for every film, but only while the list is open. A picture that arrives changes the row of its own film, found by its path, because the order may have changed meanwhile. The last 300 pictures are kept, and those in view never leave. Lengths stay, so that the total can be shown once all are known.

### Saved files

`%LOCALAPPDATA%\Glissade` holds these files. All are plain text, and deleting them forgets everything. `GLISSADE_DATA` names another folder.

| File | Content |
| --- | --- |
| `settings.txt` | The settings, the keys, the volume, and the size and last languages of subtitles |
| `films.txt` | The paths and positions of the last 300 films, whether they were seen to the end, and the two subtitles that showed together |
| `playlist.txt` | The paths of a playlist that was arranged |
| `window.txt`, `mini.txt` | The places of the window and the mini window |
| `update/` | When Glissade last looked for a new version, the version that was last announced, and a downloaded installer |

How updates work is in [Windows packages](packaging.md#updates).

## Launch time

`python launch_test.py` starts the test build 15 times on an isolated desktop, alone and with a 1080p60 H.264 video, and prints the medians. Give it several test builds to compare them.

| 0.3.0, from starting the program | Median |
| --- | ---: |
| Start screen | 347 ms |
| Window with the first picture of the video | 348 ms |
| The video plays | 681 ms |

Measured on 2026-12-28 with a Ryzen 5 5600X, a GeForce RTX 4070 and Windows 10, while other programs kept the processor busy. Version 0.3.0 only previewed SDR films opened from the beginning. The current player can also [preview a saved position](#what-the-first-frame-contains).

These times end when the test build has drawn. On the real screen, with the window that Windows opens around it, the same takes longer. [Performance comparison](comparison.md) has those times, for other players too, and says how they were measured.

### What the first frame contains

Glissade keeps the Windows window cloaked until the first draw after it is mapped. The next draw connects mpv to OpenGL. A draw before mapping would delay the visible picture by starting that connection too early.

On a normal SDR launch a second mpv can show a still while the main player starts. A resume preview seeks to the saved position with four decoder threads. It has a 180 ms budget and rejects a picture more than 150 ms from that position. The worker skips UNC resume paths and gives up the seek when the demuxer reports more than 1920 × 1200 pixels. HDR, rotation and customised picture settings keep their existing exclusions. The player still opens when there is no preview.

### Before OpenGL is ready

Loading OpenGL takes about 250 ms, and the still is decoded long before that. `src/curtain.rs` shows it meanwhile in a plain layered window at the saved place of the real one. It draws the picture and the bars on the processor the way `video.rs` and `glass.rs` do, without the title and the buttons. The real window opens above it, and one drawn desktop later it goes.

It never takes the focus and is not in the taskbar. There is none without a still, without a saved place, or when the real window is already open. It answers messages while it waits, so that other programs do not hang on it.

### Which decoder starts a film

On NVIDIA cards mpv draws hardware-decoded pictures through CUDA. Loading it stops the window's thread twice right after the first picture, for about 135 ms and 80 ms on an RTX 4070. So the processor decodes the film that a launch opens when all of this holds:

- Hardware decoding and **Start playing sooner** are both on.
- OpenGL runs on an NVIDIA card, and the computer has at least six logical processors.
- The film is H.264, up to 1920 × 1200 pixels and 60 frames per second. The mpv that decodes the still reads this. Without one, for example with customised picture settings, hardware decoding is used as before.

Light films opened later in that window also stay on the processor. A heavier one makes `Player::reconnect` create mpv's renderer anew with CUDA and open the film again. That costs the same pause once, and hardware decoding stays in use from then on. Playing 1080p on the processor took about 0.25–0.45 of one core more here. `src/decoder.rs` holds the limits.

Starting with hardware decoding disabled skips GPU decoder interop for that renderer. After enabling hardware decoding during playback, reopen the app to restore the default interop path.

### Comparing release builds on screen

Run `python release_launch_test.py path/to/baseline.exe target/release/glissade.exe` on Windows. Keep the desktop unlocked and the player unobstructed. The test raises a window repeatedly, with a new data folder for each launch. It generates a 1080p60 H.264 video with a silent audio track and uses normal audio output. Add `--second-screen` to leave the main screen free. Add `--uhd` for 4K30 HEVC or `--software` to disable hardware decoding in both builds.

The centre of the picture changes colour after 200 ms. Resuming at 10.8 seconds has its own pair of colours to catch a preview taken from the beginning by mistake. Times start just before process creation. The CSV in `test-output/release-launch/` records when each colour reached the screen. Subtracting 200 ms from the second time estimates the start of motion, bounded by the first visible picture. It does not measure audio latency or sustained playback. Round zero warms the caches and is excluded from the medians. The default is eight measured rounds.

If the test sees the second colour but misses the first, it retries that launch once. The CSV retains both attempts and labels a miss `missed_initial_marker`, leaving the first-picture and motion times blank. Only successful samples count towards the medians. The summary shows how many rounds were usable. If a case has no usable samples, the script reports that after all rounds and exits with an error.

## Playlist with many films

`python list_test.py` opens a folder of 1,000 films three times on an isolated desktop. Give it several test builds to compare them, which take turns. For 1.0.0 the test code of the next version was added to it.

| Until it shows, median (95th percentile) | 1.0.0 | Now |
| --- | ---: | ---: |
| Opening the list | 56 ms (74 ms) | 55 ms (85 ms) |
| One picture arrives | 37 ms (42 ms) | 11 ms (17 ms) |
| Scrolling three rows, while pictures arrive | 52 ms (61 ms) | 26 ms (36 ms) |
| Rows written for 40 pictures | 40,000 | 40 |

Measured on 2026-12-29 with a Ryzen 5 5600X and a GeForce RTX 4070, on four threads at low priority.

## Memory

About 255 MB with a 1080p film, and 177 MB on the start screen, on an NVIDIA card. Measured on 2026-12-28 as the working set on an isolated desktop, with 0.3.2 and mpv options changed one at a time:

- **CUDA** takes about 97 MB of the start screen. mpv loads it as soon as it can draw, to hand decoded pictures to OpenGL on the graphics card. Without it (`gpu-hwdec-interop=no`) the start screen needs 80 MB.
- **`d3d11va-copy` instead** saves 42 MB with a 1080p film but copies every picture through main memory. With 4K60 HEVC it used 65% of a processor core instead of 11%, and 527 MB instead of 445 MB. So CUDA stays.
- **Loading CUDA with the first film** would only help the start screen, and that film would open about 0.2 seconds later.
- **No real difference** (5 MB or less): the size of the demuxer cache, decoder threads, spare frames, subtitle fonts, sound, the `fast` profile and an 8-bit framebuffer.

## Dependency updates

`vendor/` holds three changed packages. Repeat the changes when Slint is updated, as [the one for Slint's use of winit](../vendor/i-slint-backend-winit/GLINT-PATCH.md), [the one for winit itself](../vendor/winit/GLINT-PATCH.md) and [the one for `icu_segmenter_data`](../vendor/icu_segmenter_data/GLINT-PATCH.md) describe. Then write the notices again with `python third_party_notices.py`.
