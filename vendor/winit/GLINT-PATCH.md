# Glint drag patch

Upstream: winit 0.30.13, obtained from the published crate.
Modified by the Glint project on 2026-12-30.
Original sources and license notices are retained.

Only `src/platform_impl/linux/x11/event_processor.rs` is changed, where the
change is marked with `Glint:`. Windows uses this copy as well, unchanged. The
copy in Glint also has a patch for input methods, which Glissade does not need.

The names of dragged files may arrive only after the files have left the window.
Upstream still reports them, so Glissade would go on offering to open them, and the
next files dropped would open the earlier ones. Such late names are ignored.

Remove the copy when upstream does this.
