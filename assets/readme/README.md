# README screenshots

These pictures show the running application, from version 0.3.0 on, in English (`*.en.webp`) and Traditional Chinese (`*.zh.webp`):

- `opening` shows Glissade, in a build of 0.3.2 without the white window at the start, and Windows Media Player 11.2610.16.0 opening the same 1080p60 film. It is a screen recording at real speed on the test system of the performance comparison. Each program was opened once before, then three times, and the median launch is shown. The clocks stop at the first frame with the film. The plain background behind the windows was made transparent. Both versions use the same recording: the program windows are in Traditional Chinese, and only the labels are translated.
- `player` shows a video in a window, with the pointer on the timeline.
- `controls` shows full screen while the controls rise and the subtitle moves up. It is put together from several runs with the clock standing still, and slower than in the program.
- `chapters` shows the list of chapters.
- `repeat` shows a part that repeats, from version 0.3.2.
- `playlist` shows the videos of a folder. The first was seen to its end, and the second in part.
- `start` shows the start screen with two unfinished films.

`player`, `chapters`, `playlist` and `start` were taken again after 1.0.0, with the button of the playlist and the shorter start screen.

`download.en.svg` and `download.zh.svg` are the download buttons. Except them and `opening`, the pictures were taken like the pictures of `gui_test.py`: a build with the `self-test` feature runs on an isolated desktop, and `Test::picture` in `src/self_test.rs` saves the window. The steps for these pictures are not part of the repository. Only the rounded corners were added afterwards. Look at new pictures before committing them, and keep local paths out of them.

The films are still landscapes, joined with FFmpeg. The landscapes are the ones of [Glint's screenshots](https://github.com/cheng0810/glint/tree/main/assets/readme), generated with FLUX 3 Image Klein. They show no real place.
