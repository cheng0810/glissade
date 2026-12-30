# Glissade user guide

[繁體中文](guide.zh-TW.md)

Everything that Glissade does. For a quick look, start with the [README](../README.md).

## Controls

The keys for **playing**, **sound** and the **window** can be changed in the settings, under **Keys**, except `F11`, `Esc`, `0`–`9` and `Backspace`. A digit that was given to another action does that instead.

| Action | Input |
| --- | --- |
| Open a video | `Ctrl+O`, or drop it on the window |
| **Playing** | |
| Play or pause | `Space`, or click the picture |
| Back or forward | `←` / `→`, 10 seconds each |
| Play faster | Hold `→`, and let go to return |
| Go to 0%–90% of the video | `0`–`9` |
| Back to the place before the last jump | `Backspace` |
| Previous or next frame | `,` / `.` |
| Previous or next video | `Page Up` / `Page Down` |
| Repeat a part, or stop | `R` |
| **Sound** | |
| Volume | `↑` / `↓`, or the mouse wheel over the picture |
| Mute | `M` |
| **Window** | |
| Full screen | `F`, `F11` or a double-click on the picture; `Esc` leaves it |
| Mini window | `P`; again, or a double-click, to return |
| Keep on top | `T` |
| Playlist | `L` |
| Screenshot | `S` |
| **More** | |
| Open the menu | Right-click the picture |
| Settings | `Ctrl+,` |
| Use the buttons by keyboard | `Tab` moves, `Enter` presses |

The media keys of a keyboard work too.

## Playing

- **Continue watching:** a film goes on where it stopped, and **Start over** in the message goes back to the beginning. After less than 10 seconds, or within the last 5%, it starts anew the next time. While no film is open, the last two unfinished ones are listed. Point at one and press **✕** to take it out of the list, which also forgets where it stopped and how it was shown. **Undo** in the message brings it back.
- **Timeline:** click or drag to go somewhere. Under the pointer it shows the picture, the time and the chapter.
- **Way back:** `Backspace` returns to the place before the last jump, and pressing it again undoes that. Jumps are those on the timeline, to a chapter, with a digit, and **Start over**. Dragging counts as one. Another video begins without any.
- **Time left:** click the total time in the control bar to switch between the two. The choice is remembered.
- **Chapters:** if a film has them, the control bar gets a button for a list with pictures.
- **Playback speed:** from 0.5 to 2 times in the control bar or the right-click menu. **Usual speed** in the settings goes from 0.25 to 3.
- **Repeat a part:** begins with the line that is spoken, or with 10 seconds without subtitles. The control bar shows the start A and the end B, which move by 0.5 seconds, or by dragging their marks on the timeline.
- **Frame by frame:** opened from the right-click menu. The control bar then has buttons for one frame back and forward.

## Subtitles and audio tracks

- **Found by themselves:** subtitles named like the film beside it, and those in a folder `Subs`, `Sub`, `Subtitles` or `字幕`.
- **Your own:** drop a file on the window, or choose **Load a subtitle file…** in the subtitle menu. SRT, ASS, SSA, VTT, SUB, SUP, SMI and IDX are supported.
- **Two languages:** press **+** beside another one in the subtitle menu to show it above the first. The film shows both again the next time.
- **Out of step:** change **Delay** in the subtitle menu by 0.1 seconds. It is remembered for each film. **Size** is in the same menu.
- **Audio tracks:** in the right-click menu.

## Picture

**Picture** in the right-click menu changes the proportions (16:9, 4:3, 21:9), fills the window, zooms and rotates. This is remembered for each film, and **Reset this film**, pressed twice, takes all of it back.

Screenshots have the size of the video and include subtitles. They go to the folder `Glissade` in Pictures, which can be changed in the settings, under **General**.

## Playlist

The list begins with the videos of the folder, in the order of File Explorer. The next one follows by itself. With more than one, the control bar has a button for the list.

- Drag to change the order. **Add videos…**, or dropping videos on the open list, adds others.
- A list that was changed stays for the next time.
- **Reset list**, pressed twice, returns to the videos of the folder. Taking a video off the list does not delete its file.

## Mini window

It stays above other windows, keeps the proportions of the film, and remembers its place and size. Drag the picture to move it, and an edge to resize it.

## Settings

| Page | Content |
| --- | --- |
| **General** | Language, one window for all videos, when the controls of full screen leave, the folder for screenshots, default player, clearing the play history, updates and the version |
| **Play** | Whether to go on where a film stopped, what follows at its end, seconds to skip, usual speed, and the speed while the forward key is held |
| **Picture** | Quality, debanding, brightness, contrast and saturation, with deinterlacing and hardware decoding under **Advanced** |
| **Sound** | Preferred language, output device, night mode, volume limit, stereo from more channels, and delay |
| **Subtitles** | Preferred language, loading by themselves, font, color, outline, a shaded background, and whether ASS files get this look too |
| **Keys** | Click one and press the new key, or `Esc` to cancel. **Restore**, pressed twice, returns all of them to the defaults |

- **Night mode** makes quiet speech louder and loud noise softer.
- With **Quality** at **Low power**, the controls and menus do without glass.
- **Start playing sooner**, under **Advanced**, lets the processor decode ordinary 1080p films on NVIDIA cards. They start moving about 0.1 seconds sooner and use a little more of the processor. Turn it off to always decode on the graphics card.
- A click on a value between **−** and **+** returns it to the default.

## Updates

At most once a day, ten seconds after the start, Glissade asks GitHub for the newest version. When there is one:

- The message at the upper right comes once for each version, and waits while a film fills the screen.
- A small dot on the settings button, the first entry of the right-click menu and the first row of the settings stay until it is installed.

The installed edition downloads only when asked, and installs when Glissade closes, or at once with **Restart now**. A download that did not work says why and offers **Try again**. The portable edition opens the download page. With **Check for updates** turned off in the settings, Glissade does not go online.

The dot, and the message that comes only once, are in versions after 1.0.0.

## Saved data

Settings, play history and window places stay on this computer, in `%LOCALAPPDATA%\Glissade`. The history holds the places in the last 300 films, and can be cleared in the settings, under **General**.

## Current limits

- HDR video is shown in SDR.
- Pictures on the timeline can be a few seconds off, because they come from the nearest keyframe.
- Subtitles that are part of the picture, and lines with a fixed position in ASS files, do not move up.
