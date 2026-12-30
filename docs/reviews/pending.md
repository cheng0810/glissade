# Review findings

Findings that were put off, and what became of them. Pending does not mean accepted.

## LINUX-1: Names that differ only in case are one film (P2, fixed)

- **Fixed:** `folder::same` compares paths everywhere, and ignores case only on Windows. Tests in `src/memory.rs` and `src/folder.rs`.
- **Where:** `place` in `src/folder.rs`, the lookups in `src/memory.rs`, and `src/playlist.rs`. Base `d541564`, branch `feat/linux-port`.
- **When:** a Linux folder has `Film.mkv` and `film.mkv`.
- **Impact:** playing one forgets where the other stopped, and Next can open the same film again.

## LINUX-2: A second window never takes later films (P3, fixed)

- **Fixed:** every window waits for a lock beside the socket, and the next one listens when the first closes. Test in `src/linux/single.rs`.
- **Where:** `bind` and `listen` in `src/linux/single.rs`. Base `d541564`, branch `feat/linux-port`.
- **When:** two windows are open and the first one closes.
- **Impact:** the next film opens in a third window. On Windows the second one takes it.

## LINUX-3: Building again can crash a Glissade that runs from `target/` (P3, fixed)

- **Fixed:** outside Windows `build.rs` copies to another name, renames it and keeps the date.
- **Where:** the copy of libmpv in `build.rs`. Base `d541564`, branch `feat/linux-port`.
- **When:** the build script runs again on Linux while that Glissade is open. It writes into the library in use, and copies it every time because the copy has another date.
- **Impact:** development only. The installer replaces files instead.

## LINUX-4: Leaving the mini window sometimes maximizes (P3, pre-existing, fixed)

- **Fixed:** outside Windows the state of the window is read 100 ms after its last move or change of size, when it is settled. Checked by `drag_test.py`.
- **Where:** `Tracker::update` in `src/window_state.rs`. Base `b9b3fa7`, branch `feat/linux-port`.
- **When:** on GNOME under X11 a maximized window enters and leaves full screen, is restored, enters full screen again, then the mini window, and leaves that. Seen in two of four runs, in one of them five of five times.
- **Cause:** the size arrives before the window counts as restored, so the tracker notes it as still maximized.
- **Impact:** the window opens maximized instead of at its size. Restoring it again helps.

## LINUX-5: The smallest icons are not quite opaque where sky and hill meet (P3, pending)

- **Where:** the path of the sky in `assets/icons/app.svg`. Branch `feat/linux-port`.
- **When:** the SVG is drawn at 16 to 32 pixels. The lowest opacity there is 228 of 255 at 16 pixels, 243 at 24 and 251 at 32, and full from 48 on.
- **Impact:** some pixels are slightly lighter or darker. No line shows, even enlarged.
- **Remedy:** let the sky reach a little further below the hill. The pale edge at the sides would then get a little longer.
- **Why later:** it cannot be seen.

## LINUX-6: A maximized window opens restored the next time (P3, pre-existing, fixed)

- **Fixed:** the window is marked as maximized before it is shown. Checked by `desktop_test.py`.
- **Where:** `restore` and `put` in `src/window_state.rs`. Base `24997b7`, branch `feat/linux-port`.
- **When:** Glissade is closed while maximized, on GNOME under X11. Four of four times when started with such a `window.txt`, also in the build before.
- **Cause:** winit asks the window manager, which does not listen before it knows the window. Closing the window at its size then forgets the choice.
- **Impact:** the window has to be maximized again after every start. It shows more since LINUX-4 was fixed. Before, the maximized size was often noted as the usual one, and GNOME maximizes a window that large.

## LINUX-7: The screen may go off when the desktop's service starts again during a film (P3, pending)

- **Where:** `pass_on` in `src/linux/awake.rs`. Base `53b8145`, branch `feat/linux-port`.
- **When:** the owner of `org.freedesktop.ScreenSaver` starts again while a film plays. Seen on a bus of its own: no new wish came within 3 seconds. From reading the code, the same goes for a service that is not there yet when the film starts.
- **Impact:** the screen can go off or lock until the film is paused and played again.
- **Remedy:** watch who owns the name, and ask a new owner again while a film plays.
- **Why later:** the service rarely starts again during a film.

## LINUX-8: Films whose names are not valid UTF-8 do not open (P3, pre-existing, pending)

- **Where:** paths go through `to_string_lossy`, for example in `Player::open` in `src/main.rs`. Base `53b8145`, branch `feat/linux-port`.
- **When:** a Linux file name has bytes that are not UTF-8, as from an old archive. One such film never got as far as offering a player to the desktop. The cause is from reading the code.
- **Impact:** the film has to be renamed first.
- **Remedy:** keep paths as the system gives them, also in the saved files.
- **Why later:** rare, and it changes much shared code.

## LINUX-9: The mini window loses its proportions beyond the size of the screen (P3, pending)

- **Where:** `keep_proportions` in `src/linux/desktop.rs`. Base `6856be0`, branch `feat/linux-port`.
- **When:** on GNOME under X11 a corner of the mini window is dragged into the top panel, or on after the window nearly fills the screen.
- **Cause:** GNOME's own limits win over the proportions. A bare X11 window with the same hints ends at the same sizes.
- **Impact:** 1896x1028 instead of 16:9, and with further drags a strip such as 178x1078, partly off the screen. Opening a film gives it the right shape again.
- **Remedy:** perhaps a largest size with the film's proportions inside the work area. Not tried.

## LINUX-10: A window partly off the screen comes back moved after the mini window (P3, pre-existing, pending)

- **Where:** `leave_mini` in `src/mini.rs` and `put` in `src/window_state.rs`. Seen on base `6856be0` too.
- **When:** on GNOME under X11 the usual window reaches beyond the edge of the screen, then P is pressed twice.
- **Cause:** probably GNOME, which seems to keep a window that was wholly on the screen there when a program moves it.
- **Impact:** 1152x756 at 1616,729 comes back at 768,324. The size is right, and full screen alone returns it to its place.

## LINUX-11: Opening a film waits for its drive to look for subtitle folders (P3, pending)

- **Where:** `Player::open` in `src/main.rs`, through `subtitle_folders` in `src/folder.rs`. Base `3ad60e0`, branch `feat/linux-port`.
- **When:** the film is on a slow or lost network drive, or one that sleeps. Up to 12 folder names are tried before mpv gets the film. From reading the code.
- **Impact:** the window stands still meanwhile, about 0.24 s at 20 ms each, and until a lost drive is back.
- **Remedy:** look on another thread, then load the film if it is still the one wanted.
- **Why later:** local drives answer at once, and opening would have to wait for another thread.

## LINUX-12: A file dialog of zenity takes the shapes of characters from Glissade (P3, pending)

- **Where:** `choose_shapes` in `src/linux/fonts.rs`, and `rfd`, which starts zenity itself. Base `eb864a7`, branch `feat/linux-port`.
- **When:** the desktop has no portal for file dialogs, and its language is Japanese or another with its own shapes. From reading the code.
- **Impact:** Chinese characters in that dialog have the Taiwanese shapes.
- **Remedy:** none without a change in `rfd`.
- **Why later:** the dialog works, and most desktops have a portal.

## LINUX-13: A dropped file may open the one before it (P2, pre-existing, fixed)

- **Fixed:** the copy of winit in `vendor/winit` ignores a name that comes after the file has left, as in Glint, where the wrong file was seen to open. `desktop_test.py` drops a file after such a name.
- **Where:** winit 0.30.13, `platform_impl/linux/x11/event_processor.rs`, found on `eafe5e5`, `feat/linux-port`.
- **When:** a file leaves the window before the program it came from has told its name. The late name stays in `dnd.result`, which `XdndEnter` does not clear, and `XdndPosition` then asks for no other. That no other is asked for was seen with the drag of `desktop_test.py`; that the earlier file opens is from reading.
- **Impact:** the next file that is dropped shows no frame, and the earlier one opens in its place.
- **Remedy:** clear the result when a drag enters. That needs a patched winit, or a fixed release, so it waits for a decision.

## LINUX-14: A file that comes back at once shows no frame (P3, fixed)

- **Fixed:** with LINUX-13 the wait of 0.3 s is gone.
- **Where:** `WindowEvent::HoveredFile` in `src/main.rs`. Base `eafe5e5`, branch `feat/linux-port`.
- **When:** a dragged file leaves the window and is over it again within 0.3 s. It is taken for a name that came too late. From reading the code.
- **Impact:** 放開以開啟 does not show until the file leaves once more. Dropping it works.
- **Remedy:** ask where the pointer is as well, within that time.
- **Why later:** it is rare, only the hint is missing, and clearing the name in winit for LINUX-13 may settle both.

## LINUX-15: A drag that ends without a word leaves its frame or its name (P3, pending)

- **Where:** `platform_impl/linux/x11/event_processor.rs` in `vendor/winit`, and `dragging-file` in `src/main.rs`. Base `b982cdb`, branch `feat/linux-port`. From reading the code.
- **When:** the program that a file is dragged from ends while the file is over the window. Or a second drag begins before the late name of the first arrives, and is dropped before its own.
- **Impact:** 放開以開啟 stays until another drag leaves or is dropped. The next file dropped may open the earlier one, as in LINUX-13.
- **Remedy:** forget everything when a drag enters, and compare the time of the answer with that of the question. Best in Glint too, whose copy of winit has the same change.
- **Why later:** both are rare.
