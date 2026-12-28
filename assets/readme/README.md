# README screenshots

These pictures show the running application, versions 0.3.0 and 0.3.2, in English (`*.en.webp`) and Traditional Chinese (`*.zh.webp`):

- `player` shows a video in a window, with the pointer on the timeline.
- `controls` shows full screen while the controls rise and the subtitle moves up. It is put together from several runs with the clock standing still, and slower than in the program.
- `chapters` shows the list of chapters.
- `repeat` shows a part that repeats, from version 0.3.2.
- `playlist` shows the videos of a folder. The first was seen to its end, and the second in part.
- `start` shows the start screen with two unfinished films.

They were taken like the pictures of `gui_test.py`: a build with the `self-test` feature runs on an isolated desktop, and `Test::picture` in `src/self_test.rs` saves the window. The steps for these pictures are not part of the repository. Only the rounded corners were added afterwards. Look at new pictures before committing them, and keep local paths out of them.

The films are still landscapes, joined with FFmpeg. The landscapes are the ones of [Glint's screenshots](https://github.com/cheng0810/glint/tree/main/assets/readme), generated with FLUX 3 Image Klein. They show no real place.
