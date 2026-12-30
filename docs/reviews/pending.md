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
