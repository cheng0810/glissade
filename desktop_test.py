"""What the Linux desktop learns from Glissade: python3 desktop_test.py [glissade]

Checks the media keys, that the screen stays on only while a film plays, and that the window opens
maximized, on a screen and a message bus of its own. Needs Xvfb, FFmpeg, python-xlib and
dbus-python, and takes 15 seconds.
"""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time

import dbus
from dbus.mainloop.glib import DBusGMainLoop
import dbus.service
from gi.repository import GLib
from Xlib import X, display, protocol

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'test-output/desktop'
SCREEN = ':88'
SAVER = 'org.freedesktop.ScreenSaver'
PLAYER = 'org.mpris.MediaPlayer2'
BUS = """<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"""


class Saver(dbus.service.Object):
    """Stands in for the desktop, and notes who wants the screen to stay on."""
    held = set()
    asked = 0

    @dbus.service.method(SAVER, in_signature='ss', out_signature='u')
    def Inhibit(self, _program, _reason):
        Saver.asked += 1
        self.held.add(Saver.asked)
        return Saver.asked

    @dbus.service.method(SAVER, in_signature='u')
    def UnInhibit(self, wish):
        self.held.remove(int(wish))


def within(seconds, true):
    """Whether it becomes true in time."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            if true():
                return True
        except dbus.DBusException:
            pass
        time.sleep(0.05)
    return False


def main():
    program = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / 'target/release/glissade').resolve()
    (OUTPUT / 'data').mkdir()
    (OUTPUT / 'data/window.txt').write_text('100 100 1000 600 1\n')
    for name in ('film 1', 'film 2'):
        subprocess.run(['ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=s=640x360:r=30:d=60', '-c:v',
                        'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', OUTPUT / f'{name}.mkv'], check=True)
    DBusGMainLoop(set_as_default=True)
    dbus.mainloop.glib.threads_init()
    serving = dbus.SessionBus(private=True)
    name = dbus.service.BusName(SAVER, serving)
    Saver(serving, '/org/freedesktop/ScreenSaver')
    threading.Thread(target=GLib.MainLoop().run, daemon=True).start()
    bus = dbus.SessionBus(private=True, mainloop=dbus.mainloop.NULL_MAIN_LOOP)
    server = subprocess.Popen(['Xvfb', SCREEN, '-screen', '0', '1280x800x24'], stderr=subprocess.DEVNULL)
    glissade = None
    failed = []

    def check(name, passed):
        print('PASS' if passed else 'FAIL', name, flush=True)
        if not passed:
            failed.append(name)

    def players():
        return [name for name in bus.list_names() if name.startswith(PLAYER)]

    try:
        time.sleep(1)
        glissade = subprocess.Popen([program, OUTPUT / 'film 1.mkv'], stderr=subprocess.DEVNULL, env={
            **os.environ, 'DISPLAY': SCREEN, 'GLISSADE_DATA': str(OUTPUT / 'data'),
            'PULSE_SERVER': 'none', 'LIBGL_ALWAYS_SOFTWARE': '1', '__GLX_VENDOR_LIBRARY_NAME': 'mesa'})
        check('the desktop finds the player', within(8, players))
        if not players():
            return
        player = bus.get_object(players()[0], '/org/mpris/MediaPlayer2')
        press = dbus.Interface(player, f'{PLAYER}.Player')
        changes = []

        def now(name):
            return player.Get(f'{PLAYER}.Player', name, dbus_interface='org.freedesktop.DBus.Properties')

        serving.add_signal_receiver(lambda _of, changed, _gone: changes.extend(changed), 'PropertiesChanged',
                                    'org.freedesktop.DBus.Properties', path='/org/mpris/MediaPlayer2')

        def title():
            return now('Metadata')['xesam:title']

        check('with the film', within(2, lambda: 'film 1' in title()))
        check('which plays', within(2, lambda: now('PlaybackStatus') == 'Playing'))
        check('and has a next one only', within(2, lambda: now('CanGoNext') and not now('CanGoPrevious')))
        check('the screen stays on', within(2, lambda: len(Saver.held) == 1))
        press.Pause()
        check('a key pauses', within(2, lambda: now('PlaybackStatus') == 'Paused'))
        check('and the screen may go off', within(2, lambda: not Saver.held))
        press.Pause()
        time.sleep(0.3)
        check('pausing twice does not play', now('PlaybackStatus') == 'Paused')
        press.PlayPause()
        check('the same key plays', within(2, lambda: now('PlaybackStatus') == 'Playing'))
        check('and the screen stays on again', within(2, lambda: len(Saver.held) == 1))
        press.Next()
        check('a key opens the next film', within(4, lambda: 'film 2' in title()))
        check('which has a previous one only', within(2, lambda: now('CanGoPrevious') and not now('CanGoNext')))
        check('the desktop was told', {'PlaybackStatus', 'Metadata', 'CanGoNext', 'CanGoPrevious'} <= set(changes))

        screen = display.Display(SCREEN)
        window = next(child for child in screen.screen().root.query_tree().children
                      if 'glissade' in (child.get_wm_class() or ()))
        state = window.get_full_property(screen.intern_atom('_NET_WM_STATE'), X.AnyPropertyType)
        sides = {screen.intern_atom(f'_NET_WM_STATE_MAXIMIZED_{side}') for side in ('HORZ', 'VERT')}
        check('the window opened maximized', state is not None and sides <= set(state.value))
        window.send_event(protocol.event.ClientMessage(
            window=window, client_type=screen.intern_atom('WM_PROTOCOLS'),
            data=(32, [screen.intern_atom('WM_DELETE_WINDOW'), X.CurrentTime, 0, 0, 0])))
        screen.sync()
        check('Glissade ends', glissade.wait(5) == 0)
        check('and the player is gone', within(2, lambda: not players()))
    finally:
        for process in (glissade, server):
            if process:
                process.terminate()
                process.wait()
        del name
        sys.exit(1 if failed else 0)


if __name__ == '__main__':
    # Never on the bus of the desktop, whose keys and screen belong to the user.
    if os.environ.get('GLISSADE_TEST_BUS') != 'own':
        shutil.rmtree(OUTPUT, ignore_errors=True)
        (OUTPUT / 'run').mkdir(parents=True, mode=0o700)
        # It starts no services either, which would look for those of the user.
        (OUTPUT / 'bus.conf').write_text(BUS)
        os.environ.update(GLISSADE_TEST_BUS='own', XDG_RUNTIME_DIR=str(OUTPUT / 'run'))
        os.execvp('dbus-run-session', ['dbus-run-session', f'--config-file={OUTPUT / "bus.conf"}', '--',
                                       sys.executable, *sys.argv])
    main()
