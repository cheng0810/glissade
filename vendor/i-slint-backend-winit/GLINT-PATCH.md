# Glint startup patch

Upstream: Slint i-slint-backend-winit 1.18.1, obtained from the published crate.
Modified by the Glint project, then named PhotoViewer, on 2026-11-02.
Original sources and license notices are retained.

Glint uses only FemtoVG/OpenGL. Upstream's Windows preflight creates and
destroys a WGL window and context before creating the actual rendering context,
so that multi-renderer applications can choose another renderer early.

This application checks glCreateShader on the actual current context instead,
before FemtoVG loads any GL functions. Missing and Windows sentinel addresses
are rejected with the same unsupported-driver error. No driver capability check
is skipped. EGL can also validate the context it actually uses.

Modified files:
- renderer/femtovg.rs: remove the throwaway Windows probe call/module.
- renderer/femtovg/glcontext.rs: validate the actual context after make_current.
- winitwindowadapter.rs: turn off the window's DWM transitions before it is first
  shown, on 2026-12-25. Windows would fade it in for about 0.1 seconds. Glint turns
  them back on after the launch, so minimizing and maximizing are animated.
- winitwindowadapter.rs, in Glissade only: keep the window cloaked until its first
  frame is drawn, on 2026-12-28. Windows showed it white for about 0.19 seconds.
- renderer/femtovg/glcontext.rs, in Glissade only: give a new window its physical size again
  after it was moved to a screen with another scale, on 2026-12-30. It opened at the scaled
  size and grew about 0.05 seconds later.
- winitwindowadapter.rs: on Windows skip the pre-map draw intended for X11.
  Windows discards it, but Glissade would count it as the first frame and
  initialize mpv's GPU renderer before revealing the actual first frame.
  Keep the cloak until the first draw after mapping the window.
- winitwindowadapter.rs, in Glissade only: outside Windows a window without a frame gets none in
  full screen either, on 2026-12-30. GNOME showed its title bar instead of the full screen.
- winitwindowadapter.rs, in Glissade only: outside Windows ask for a frame, or none, only when that
  changes, on 2026-12-30. It was asked for with every size, and GNOME moved the small window away
  while a corner of it was dragged.

This changes the timing of unsupported-driver failure. It is appropriate for
this single-renderer application; review the patch before adding other renderer
fallbacks or upgrading Slint. Do not edit Cargo's shared package cache.
