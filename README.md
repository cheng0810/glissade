<p align="right">
    <strong>EN</strong> | <a href="README.zh-TW.md">繁</a>
</p>

<div align="center">
    <img src="assets/icons/app-512.png" width="120" height="120" alt="Glissade icon">
    <h1>Glissade 流光</h1>
</div>

<p align="center">
    <em>A Windows video player that opens fast and keeps out of the picture.</em>
</p>

<p align="center">
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=e5e9f0" alt="Windows 10 x64"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/mpv-built%20in-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/mpv-built%20in-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="mpv built in"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Rust-Slint-4c566a?style=flat&amp;labelColor=3b4252&amp;logo=rust&amp;logoColor=eceff4"><img src="https://img.shields.io/badge/Rust-Slint-d8dee9?style=flat&amp;labelColor=e5e9f0&amp;logo=rust&amp;logoColor=2e3440" alt="Built with Rust and Slint"></picture>
    <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/License-GPL--3.0-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/License-GPL--3.0-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="License: GPL-3.0-only"></picture></a>
</p>

<p align="center">
    <a href="https://github.com/cheng0810/glissade/releases/latest"><img src="assets/readme/download.en.svg" height="48" alt="Download for Windows"></a>
</p>

<p align="center">
    <a href="docs/guide.md">User guide</a> · <a href="https://github.com/cheng0810/glissade/releases">What's new</a>
</p>

<p align="center">
    <img src="assets/readme/player.en.webp" alt="Glissade playing a film of a mountain lake at sunset, with a picture of a later chapter above the timeline">
</p>

<table align="center">
    <tr>
        <td align="center" width="33%"><h3>0.12 s</h3>to the first picture of a film<br><sub><a href="#performance-comparison">at 1080p. VLC: 0.57 s</a></sub></td>
        <td align="center" width="33%"><h3>Glass</h3>controls that make room<br><sub>and subtitles that move out of the way</sub></td>
        <td align="center" width="33%"><h3>0</h3>ads, accounts or tracking<br><sub>free and open source</sub></td>
    </tr>
</table>

Glissade is an open-source video player for Windows, designed for a fast start and a calm look of glass. mpv plays the video. It is the sibling of [Glint](https://github.com/cheng0810/glint), a photo viewer.

## Features

- **Fast start:** shows the first picture of the film while the player still loads.
- **A clear picture:** in a window the controls have a bar of their own below the video. In full screen they rise on glass, leave after 1.2 idle seconds, and subtitles move up to make room.
- **Format support:** MKV, MP4, WebM, MOV, AVI, WMV and more, with no codecs to install and with hardware decoding where mpv supports it.
- **Built-in mpv:** a development build of 2026-12-10, after mpv 0.42.0 ([commit `afd386480c`](https://github.com/mpv-player/mpv/commit/afd386480c)), with FFmpeg inside. [More about the build](packaging/mpv-READ-ME.txt).
- **Continue watching:** the start screen lists the last two unfinished films, and each film goes on where it stopped. Take out the ones you are done with.
- **Timeline and chapters:** a picture, the time and the chapter under the pointer, and a list of chapters with pictures.
- **Subtitles:** found beside the video or in its `Subs` folder, dropped on the window or chosen in the menu. Size, delay, font and color can be changed, and two languages can show at once.
- **Repeat a part:** begins with the line that is spoken, or with ten seconds. Move both ends in the bar or on the timeline.
- **Frame by frame:** opened from the right-click menu, for finding the exact moment.
- **Playlist:** shows the folder, and the next video follows by itself. Drag films into another order, or add others.
- **Mini window:** stays above all other windows, in the shape of the film.
- **Picture and sound:** proportions, zoom and rotation, remembered for each film, plus playback speed, screenshots and a night mode for sound.
- **Windows:** media keys, and the screen stays on while a film plays. All videos share one window, which opens where it was left and at the same volume.
- **Privacy:** no ads, accounts or tracking. Glissade goes online only to look for a new version, which can be turned off.
- **Languages:** English and Traditional Chinese.

## Performance comparison

<p align="center">
    <img src="assets/readme/opening.en.webp" alt="The same film opening side by side: the first picture shows after 0.17 seconds in Glissade and after 0.68 seconds in Windows Media Player">
    <br>
    <sub>One recorded launch of each program with the same film, at real speed. The clocks stop at the first picture.</sub>
</p>

From starting the program with a 1080p film, as the median of eight launches measured separately from the recording. Lower is better.

| Player | First picture | Playing |
| --- | ---: | ---: |
| **Glissade 1.1.0** | **0.12 s** | **0.51 s** |
| VLC | 0.57 s | 0.57 s |
| Windows Media Player | 0.71 s | 0.71 s |
| mpv.net | 0.79 s | 0.79 s |
| MPC-HC | 1.09 s | 1.09 s |

Glissade shows the first picture while the player still loads, so it stands still for about 0.4 seconds. A 4K film also shows first in Glissade, but plays about 0.06 seconds sooner in VLC.

**[See the full comparison](docs/comparison.md)** with 4K, memory, versions, limits and the test method.

## Screenshots

**Controls and subtitles in full screen**

![The controls rise on glass from the lower edge, and the subtitle moves up above them](assets/readme/controls.en.webp)

The glass is the video itself, blurred. The **Low power** picture quality does without it. The movement is slowed down here.

**Chapters**

![A rocky coast, with a glass panel that lists six chapters with their pictures](assets/readme/chapters.en.webp)

**Playlist**

![A lavender field, with a glass panel that lists five videos and how far each was watched](assets/readme/playlist.en.webp)

**Two subtitles at once**

![Tea hills in the morning mist, with English and Spanish subtitles and the menu that chooses them](assets/readme/subtitles.en.webp)

**Repeating a part**

![A waterfall among autumn trees, with the marks A and B on the timeline and their times in the bar](assets/readme/repeat.en.webp)

**Mini window**

![A small window with only the film, a play button and a timeline](assets/readme/mini.en.webp)

**Settings**

![A waterfall among autumn trees, with the picture settings on a glass panel](assets/readme/settings.en.webp)

**Start screen**

![A dusk sky, with a glass card to open a video or go on with one of two unfinished films, and a button to take one out](assets/readme/start.en.webp)

## Installation

Requires Windows 10 x64. Download one of these packages from [Releases](https://github.com/cheng0810/glissade/releases/latest):

| Package | Usage |
| --- | --- |
| **Installer** `setup.exe` | Run the installer. It needs no administrator and does not change your default video player, which you can set from the settings of Glissade, under General. |
| **Portable** `portable.zip` | Extract the whole archive, then run `glissade.exe`. Keep the `mpv` folder beside it. |

Glissade announces a new version once. After that a small dot on the settings button and the first entry of the right-click menu lead to it. The installed edition can update itself, and the portable one opens the download page. The packages are not code-signed, so Windows may show a warning. This document describes version 1.1.0.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `Space` | Play or pause |
| `←` `→` | 10 seconds back or forward; hold `→` to play at double speed |
| `0`–`9` | Go to 0%–90% of the video |
| `Backspace` | Back to the place before the last jump |
| `↑` `↓`, mouse wheel | Volume |
| `M` | Mute |
| `,` `.` | One frame back or forward |
| `Page Up` `Page Down` | Previous or next video |
| `F` `F11`, double-click | Full screen; `Esc` leaves it |
| `P` | Mini window, and back |
| `L` | Playlist |
| `R` | Repeat a part, or stop |
| `S` | Screenshot |
| `T` | Keep the window on top |
| `Tab`, `Enter` | Go to the next button, and press it |
| `Ctrl+O` | Open a video |
| `Ctrl+,` | Settings |

The keys for playing, volume, full screen, screenshots and windows can be changed in the settings. Other functions are in the right-click menu. The [user guide](docs/guide.md) has all of them.

## Current limits

- HDR video is shown in SDR.
- Pictures on the timeline can be a few seconds off, because they come from the nearest keyframe.
- Subtitles that are part of the picture, and lines with a fixed position in ASS files, do not move up.

## Building from source

Glissade is written in Rust with Slint. After [setting up the development environment](docs/development.md), run:

```powershell
.\fetch-mpv.ps1
.\build.cmd
.\target\release\glissade.exe "C:\Videos\film.mkv"
```

See also [Design](docs/design.md), [Packaging](docs/packaging.md) and [Security](SECURITY.md).

## License

Copyright (C) 2026 cheng0810. Glissade is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). mpv and the other dependencies keep their own licenses. The scenery in the screenshots was [generated with AI](assets/readme/README.md).
