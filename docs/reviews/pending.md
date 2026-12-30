# Pending review findings

Found in reviews and not fixed yet. Pending does not mean accepted.

## LINUX-1: Names that differ only in case are one film (P2, pending)

- **Where:** `place` in `src/folder.rs`, the lookups in `src/memory.rs`, and `src/playlist.rs`. Base `d541564`, branch `feat/linux-port`.
- **When:** a Linux folder has `Film.mkv` and `film.mkv`.
- **Impact:** playing one forgets where the other stopped, and Next can open the same film again.
- **Remedy:** one comparison of paths for all of them, which ignores case only on Windows.
- **Why later:** rare, and it changes shared code and its tests.

## LINUX-2: A second window never takes later films (P3, pending)

- **Where:** `bind` and `listen` in `src/linux/single.rs`. Base `d541564`, branch `feat/linux-port`.
- **When:** two windows are open and the first one closes.
- **Impact:** the next film opens in a third window. On Windows the second one takes it.
- **Remedy:** try to listen again from time to time while another window does.

## LINUX-3: Building again can crash a Glissade that runs from `target/` (P3, pending)

- **Where:** the copy of libmpv in `build.rs`. Base `d541564`, branch `feat/linux-port`.
- **When:** the build script runs again on Linux while that Glissade is open. It writes into the library in use, and copies it every time because the copy has another date.
- **Impact:** development only. The installer replaces files instead.
- **Remedy:** copy to another name and rename it, and keep the date.
