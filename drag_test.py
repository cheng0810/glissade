"""The window under X11, after a drag, in full screen, small and restored: python3 drag_test.py [glissade]

Under X11 the window manager takes the pointer for a drag and keeps the release of the button. This
plays that part on a screen of its own. No frame of the system may show
around full screen, and a restored window must not count as maximized. Needs Xvfb, FFmpeg and python-xlib, and takes 20 seconds.
"""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time

from Xlib import X, Xutil, display, protocol
from Xlib.ext import xtest

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'test-output/drag'
SCREEN = ':89'
PLAY, GEAR, OUTSIDE = (36, 722), (1072, 722), (1300, 400)
PRESSED = {'title bar': (400, 16), 'right edge': (1150, 300)}
drags = []


def manage(manager, root):
    """The window manager: shows the window, and takes the pointer when asked for a drag."""
    while True:
        try:
            event = manager.next_event()
        except Exception:  # The screen is gone.
            return
        if event.type == X.MapRequest:
            event.window.map()
            event.window.set_input_focus(X.RevertToParent, X.CurrentTime)
        elif event.type == X.ConfigureRequest:
            event.window.configure(x=0, y=0, width=event.width, height=event.height)
        elif event.type == X.ButtonRelease:
            manager.ungrab_pointer(X.CurrentTime)
        elif event.type == X.ClientMessage and manager.get_atom_name(event.client_type) == '_NET_WM_MOVERESIZE':
            drags.append(root.grab_pointer(False, X.ButtonReleaseMask | X.PointerMotionMask, X.GrabModeAsync,
                                           X.GrabModeAsync, X.NONE, X.NONE, X.CurrentTime))
        manager.sync()


def picture(x, y):
    return subprocess.run(['ffmpeg', '-v', 'error', '-f', 'x11grab', '-video_size', '1152x756', '-i', SCREEN,
                           '-frames:v', '1', '-vf', f'crop=240:60:{x}:{y}', '-f', 'rawvideo', '-'],
                          check=True, capture_output=True).stdout


def paused():
    before = picture(890, 70)
    time.sleep(0.4)
    return before == picture(890, 70)


def main():
    program = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / 'target/release/glissade').resolve()
    shutil.rmtree(OUTPUT, ignore_errors=True)
    (OUTPUT / 'run').mkdir(parents=True, mode=0o700)
    film = OUTPUT / 'film.mkv'
    subprocess.run(['ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=s=1280x720:r=30:d=60', '-c:v', 'libx264',
                    '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', film], check=True)
    server = subprocess.Popen(['Xvfb', SCREEN, '-screen', '0', '1400x756x24'], stderr=subprocess.DEVNULL)
    glissade = None
    failed = []

    def check(name, passed):
        print('PASS' if passed else 'FAIL', name, flush=True)
        if not passed:
            failed.append(name)

    try:
        time.sleep(1)
        if server.poll() is not None:
            sys.exit(f'Xvfb could not open {SCREEN}.')
        manager = display.Display(SCREEN)
        root = manager.screen().root
        root.change_attributes(event_mask=X.SubstructureNotifyMask | X.SubstructureRedirectMask)
        manager.sync()
        threading.Thread(target=manage, args=(manager, root), daemon=True).start()
        glissade = subprocess.Popen([program, film], stderr=subprocess.DEVNULL, env={
            **os.environ, 'DISPLAY': SCREEN, 'GLISSADE_DATA': str(OUTPUT / 'data'),
            'XDG_RUNTIME_DIR': str(OUTPUT / 'run'), 'PULSE_SERVER': 'none',
            'LIBGL_ALWAYS_SOFTWARE': '1', '__GLX_VENDOR_LIBRARY_NAME': 'mesa'})
        user = display.Display(SCREEN)

        def move(place):
            xtest.fake_input(user, X.MotionNotify, x=place[0], y=place[1])
            user.sync()
            time.sleep(0.15)

        def click(place):
            move(place)
            for kind, wait in ((X.ButtonPress, 0.1), (X.ButtonRelease, 0.5)):
                xtest.fake_input(user, kind, 1)
                user.sync()
                time.sleep(wait)

        time.sleep(3.5)
        click(PLAY)
        check('the button pauses', paused())
        click(PLAY)
        check('and plays', not paused())
        for name, place in PRESSED.items():
            count = len(drags)
            click(place)
            check(f'the {name} starts a drag', len(drags) == count + 1)
            click(PLAY)
            check(f'the button pauses after the {name}', paused())
            check('and starts no other drag', len(drags) == count + 1)
            move(GEAR)
            time.sleep(0.6)
            lit = picture(860, 620)
            move(OUTSIDE)
            time.sleep(0.6)
            check('nothing stays lit once the pointer has left', lit != picture(860, 620))
            click(PLAY)
        motif = user.intern_atom('_MOTIF_WM_HINTS')

        def framed(window):
            hints = window.get_full_property(motif, X.AnyPropertyType)
            return bool(hints and hints.value[2]) or any(framed(child) for child in window.query_tree().children)

        key = user.keysym_to_keycode(ord('f'))
        for name in ('entering', 'leaving'):
            for kind in (X.KeyPress, X.KeyRelease):
                xtest.fake_input(user, kind, key)
            user.sync()
            time.sleep(0.6)
            check(f'no system frame after {name} full screen', not framed(user.screen().root))

        window = next(child for child in user.screen().root.query_tree().children
                      if 'glissade' in (child.get_wm_class() or ()))

        def proportions():
            hints = window.get_wm_normal_hints()
            return hints.min_aspect.num / hints.min_aspect.denum if hints.flags & Xutil.PAspect else None

        mini = user.keysym_to_keycode(ord('p'))
        for name, wanted in (('the small window keeps to the film', 16 / 9), ('the usual window does not', None)):
            for kind in (X.KeyPress, X.KeyRelease):
                xtest.fake_input(user, kind, mini)
            user.sync()
            time.sleep(0.6)
            got = proportions()
            check(name, got == wanted or bool(got and wanted) and abs(got - wanted) < 0.01)
            if wanted:
                least = window.get_wm_normal_hints()
                check('also at its least size', abs(least.min_width / least.min_height - wanted) < 0.01)
        state, atom = user.intern_atom('_NET_WM_STATE'), user.intern_atom('ATOM')
        maximized = [user.intern_atom(f'_NET_WM_STATE_MAXIMIZED_{side}') for side in ('HORZ', 'VERT')]
        # The size comes first, as with GNOME.
        for width, states in ((1400, maximized), (1152, [])):
            window.configure(width=width)
            user.sync()
            time.sleep(0.04)
            window.change_property(state, atom, 32, states)
            user.sync()
            time.sleep(0.6)
        window.send_event(protocol.event.ClientMessage(
            window=window, client_type=user.intern_atom('WM_PROTOCOLS'),
            data=(32, [user.intern_atom('WM_DELETE_WINDOW'), X.CurrentTime, 0, 0, 0])))
        user.sync()
        glissade.wait(5)
        place = (OUTPUT / 'data/window.txt').read_text().split()
        check(f'a restored window is remembered as such: {" ".join(place)}', place[2:] == ['1152', '756', '0'])
    finally:
        for process in (glissade, server):
            if process:
                process.terminate()
                process.wait()
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
