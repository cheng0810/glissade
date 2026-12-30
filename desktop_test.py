"""What the Linux desktop learns from Glissade: python3 desktop_test.py [glissade]

Checks the media keys, that the screen stays on only while a film plays, that the window opens
maximized, the menu of the window, a file held over it, the setting for animations, the news of a
version, and becoming the default player, on a screen, a message bus and in
a home of its own. Needs Xvfb, FFmpeg, python-xlib, dbus-python and xdg-utils, and takes 20 seconds.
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
from Xlib import X, XK, display, protocol
from Xlib.ext import xtest

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'test-output/desktop'
SCREEN = ':88'
SAVER = 'org.freedesktop.ScreenSaver'
PLAYER = 'org.mpris.MediaPlayer2'
PORTAL = 'org.freedesktop.portal.Desktop'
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


class Portal(dbus.service.Object):
    """Stands in for the settings of the desktop."""
    asked = set()

    @dbus.service.method('org.freedesktop.portal.Settings', in_signature='ss', out_signature='v')
    def Read(self, area, key):
        self.asked.add((str(area), str(key)))
        return dbus.Boolean(False, variant_level=1)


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


def make_home():
    """A home where another player is the default, and stand-ins for the web."""
    home, programs = OUTPUT / 'home', OUTPUT / 'programs'
    (home / '.config').mkdir(parents=True)
    (home / '.local/share/applications').mkdir(parents=True)
    programs.mkdir()
    for name in ('glissade', 'other'):
        shutil.copy(ROOT / 'packaging/linux/glissade.desktop', home / f'.local/share/applications/{name}.desktop')
    (home / '.config/mimeapps.list').write_text(
        '[Default Applications]\nvideo/mp4=other.desktop\nvideo/x-matroska=other.desktop\ntext/plain=other.desktop\n')
    # Slow, and tells when two of them write at the same time.
    choose = f"""if [ "$1" = default ]; then
    echo >> "{OUTPUT}/chosen.txt"
    mkdir "{OUTPUT}/writing" || touch "{OUTPUT}/together"
    sleep 0.5
fi
{shutil.which('xdg-mime')} "$@"
[ "$1" != default ] || rmdir "{OUTPUT}/writing"
"""
    for name, does in (('xdg-mime', choose), ('curl', 'printf https://github.com/cheng0810/glissade/releases/tag/v99.0.0'),
                       ('xdg-open', f'echo "$1" >> "{OUTPUT}/opened.txt"')):
        (programs / name).write_text(f'#!/bin/sh\n{does}\n')
        (programs / name).chmod(0o755)
    without = {name: value for name, value in os.environ.items()
               if name not in ('XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_CONFIG_DIRS', 'XDG_DATA_DIRS')}
    return {**without, 'HOME': str(home), 'PATH': f'{programs}:{os.environ["PATH"]}'}


def main():
    program = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / 'target/release/glissade').resolve()
    (OUTPUT / 'data').mkdir()
    (OUTPUT / 'data/window.txt').write_text('100 100 1000 600 1\n')
    for name in ('film 1', 'film 2'):
        subprocess.run(['ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=s=640x360:r=30:d=60', '-c:v',
                        'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', OUTPUT / f'{name}.mkv'], check=True)
    home = make_home()
    DBusGMainLoop(set_as_default=True)
    dbus.mainloop.glib.threads_init()
    serving = dbus.SessionBus(private=True)
    name = dbus.service.BusName(SAVER, serving)
    Saver(serving, '/org/freedesktop/ScreenSaver')
    portal = dbus.service.BusName(PORTAL, serving)
    Portal(serving, '/org/freedesktop/portal/desktop')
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
            **home, 'DISPLAY': SCREEN, 'GLISSADE_DATA': str(OUTPUT / 'data'),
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

        check('the desktop is asked about animations', within(2, lambda: (
            'org.gnome.desktop.interface', 'enable-animations') in Portal.asked))

        # A window manager would hear this.
        root, atom, place = screen.screen().root, screen.intern_atom, window.get_geometry()
        root.change_attributes(event_mask=X.SubstructureNotifyMask)
        xtest.fake_input(screen, X.MotionNotify, x=place.x + 400, y=place.y + 16)
        for kind in (X.ButtonPress, X.ButtonRelease):
            xtest.fake_input(screen, kind, 3)
        screen.sync()

        def menu_wanted():
            while screen.pending_events():
                event = screen.next_event()
                if event.type == X.ClientMessage and event.client_type == atom('_GTK_SHOW_WINDOW_MENU'):
                    return event.window == window and list(event.data[1][1:3]) == [place.x + 400, place.y + 16]
            return False

        check('a right-click on the title bar asks for the menu of the window', within(2, menu_wanted))
        root.change_attributes(event_mask=0)

        # A file from another program, which may tell its name late.
        source = root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
        files, selection = atom('text/uri-list'), atom('XdndSelection')
        source.set_selection_owner(selection, X.CurrentTime)

        def tell(kind, *data):
            window.send_event(protocol.event.ClientMessage(window=window, client_type=atom(kind), data=(
                32, [source.id, *data, *[0] * (4 - len(data))])))
            screen.sync()

        def asked_for_name():
            while screen.pending_events():
                event = screen.next_event()
                if event.type == X.SelectionRequest:
                    return event

        def answer(request):
            request.requestor.change_property(request.property, files, 8, (OUTPUT / 'film 2.mkv').as_uri().encode())
            request.requestor.send_event(protocol.event.SelectionNotify(
                time=request.time, requestor=request.requestor, selection=selection, target=files, property=request.property))
            screen.sync()

        def framed():
            edge = window.get_image(9, place.height // 2, 1, 1, X.ZPixmap, 0xffffffff).data
            return bytes(edge[:3]) == b'\xe8\x9b\xb7'

        def hold():
            tell('XdndEnter', 5 << 24, files)
            tell('XdndPosition', 0, place.x + 400 << 16 | place.y + 300, 0, atom('XdndActionCopy'))
            end = time.monotonic() + 2
            while time.monotonic() < end:
                if request := asked_for_name():
                    return request
                time.sleep(0.02)

        answer(hold())
        check('a frame shows while a file is held over the window', within(2, framed))
        tell('XdndLeave')
        check('and goes with the file', within(2, lambda: not framed()))
        late = hold()
        tell('XdndLeave')
        answer(late)
        check('a name that comes too late shows none', not within(1, framed))
        # winit keeps that name until a drag leaves: LINUX-13 in docs/reviews/pending.md.
        tell('XdndEnter', 5 << 24, files)
        tell('XdndLeave')
        time.sleep(0.5)
        answer(hold())
        check('the next file has one again', within(2, framed))
        xtest.fake_input(screen, X.MotionNotify, x=place.x + 420, y=place.y + 300)
        screen.sync()
        check('and none is left once the pointer is back', within(2, lambda: not framed()))

        def press_keys(*names):
            codes = [screen.keysym_to_keycode(XK.string_to_keysym(name)) for name in names]
            for kind, order in ((X.KeyPress, codes), (X.KeyRelease, codes[::-1])):
                for code in order:
                    xtest.fake_input(screen, kind, code)
            screen.sync()

        def click(from_right, y):
            place = window.get_geometry()
            xtest.fake_input(screen, X.MotionNotify, x=place.x + place.width - from_right, y=place.y + y)
            screen.sync()
            time.sleep(0.2)
            for kind in (X.ButtonPress, X.ButtonRelease):
                xtest.fake_input(screen, kind, 1)
                screen.sync()
                time.sleep(0.1)

        def picture(name):
            subprocess.run(['ffmpeg', '-v', 'error', '-f', 'x11grab', '-video_size', '1280x800', '-i', SCREEN,
                            '-frames:v', '1', OUTPUT / name], check=True)

        def default(kind):
            return subprocess.run(['xdg-mime', 'query', 'default', kind], env=home, capture_output=True,
                                  text=True).stdout.strip()

        seen, opened = OUTPUT / 'data/update/seen.txt', OUTPUT / 'opened.txt'
        check('a new version is found', within(12, lambda: '99.0.0' in seen.read_text() if seen.exists() else False))
        window.set_input_focus(X.RevertToParent, X.CurrentTime)
        press_keys('Control_L', 'comma')
        time.sleep(0.6)
        click(270, 110)
        check('and its page opens', within(3, lambda: opened.exists()))
        check('which is that of the releases', opened.exists() and
              opened.read_text().strip() == 'https://github.com/cheng0810/glissade/releases/latest')
        picture('before.png')
        check('nothing changes the default player unasked', default('video/mp4') == 'other.desktop')
        click(70, 356)
        click(70, 356)
        kinds = ('video/mp4', 'video/x-matroska', 'video/webm')
        check('the button does', within(5, lambda: all(default(kind) == 'glissade.desktop' for kind in kinds)))
        chosen = OUTPUT / 'chosen.txt'
        check('two presses take turns', within(5, lambda: len(chosen.read_text()) == 2
              and not (OUTPUT / 'writing').exists()) and not (OUTPUT / 'together').exists())
        check('and leave other files alone', default('text/plain') == 'other.desktop')
        time.sleep(0.8)
        picture('after.png')
        click(70, 356)
        time.sleep(0.6)
        window.send_event(protocol.event.ClientMessage(
            window=window, client_type=screen.intern_atom('WM_PROTOCOLS'),
            data=(32, [screen.intern_atom('WM_DELETE_WINDOW'), X.CurrentTime, 0, 0, 0])))
        screen.sync()
        check('Glissade ends', glissade.wait(5) == 0)
        check('a later press changed nothing', len(chosen.read_text()) == 2)
        check('and the player is gone', within(2, lambda: not players()))
    finally:
        for process in (glissade, server):
            if process:
                process.terminate()
                process.wait()
        del name, portal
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
