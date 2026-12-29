"""Compare release builds on the visible Windows desktop using a generated, silent film.

    python release_launch_test.py path/to/baseline.exe target/release/glissade.exe

Keep the player unobstructed. Each process uses a fresh data folder. Both builds use
the normal audio output. The player is raised without requesting focus. Only a
point in the centre of the test window is sampled. Requires Python and FFmpeg.
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
import csv
import os
from pathlib import Path
import random
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'test-output' / 'release-launch'
# The centre changes colour 200 ms into playback. Resuming at 10.8 s has a
# different pair of colours, so a preview of the beginning cannot count.
COLOURS = ('c45728', '307ec8', 'b03b95', '289b60')
RESUME = 10.8
CHANGE = 200
SIZE = (1080, 650)
user = C.WinDLL('user32')
gdi = C.WinDLL('gdi32')
user.GetDC.restype = W.HDC
visit = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
user.IsWindowVisible.argtypes = [W.HWND]
user.GetWindowRect.argtypes = [W.HWND, C.POINTER(W.RECT)]
user.SetWindowPos.argtypes = [W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT]
user.ReleaseDC.argtypes = [W.HWND, W.HDC]
user.WindowFromPoint.argtypes = [W.POINT]
user.WindowFromPoint.restype = W.HWND
user.GetWindowThreadProcessId.argtypes = [W.HWND, C.POINTER(W.DWORD)]
user.GetClassNameW.argtypes = [W.HWND, W.LPWSTR, C.c_int]
user.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
gdi.GetPixel.argtypes = [W.HDC, C.c_int, C.c_int]
gdi.GetPixel.restype = W.DWORD


class MONITORINFO(C.Structure):
    _fields_ = [('size', W.DWORD), ('screen', W.RECT), ('work', W.RECT), ('flags', W.DWORD)]


def corner(second):
    """Where the window goes: at the upper right of the main screen, or of another one."""
    areas = {}

    @C.WINFUNCTYPE(W.BOOL, W.HMONITOR, W.HDC, C.POINTER(W.RECT), W.LPARAM)
    def look(monitor, *_):
        info = MONITORINFO(size=C.sizeof(MONITORINFO))
        user.GetMonitorInfoW(W.HMONITOR(monitor), C.byref(info))
        areas.setdefault(not info.flags & 1, info.work)
        return True

    user.EnumDisplayMonitors(None, None, look, 0)
    if second not in areas:
        sys.exit('There is no second screen.')
    area = areas[second]
    return max(area.left, area.right - SIZE[0] - 20), area.top + 24


def make_film(path, uhd):
    if uhd:
        source = 'testsrc2=s=3840x2160:r=30:d=12'
        video = ['-c:v', 'libx265', '-preset', 'ultrafast', '-x265-params',
                 'pools=4:keyint=60:scenecut=0:log-level=error']
    else:
        source = 'testsrc2=s=1920x1080:r=60:d=12'
        video = ['-c:v', 'libx264', '-threads', '4', '-preset', 'veryfast', '-g', '120', '-sc_threshold', '0']
    filters = []
    for colour, span in zip(COLOURS, ['lt(t,0.2)', 'between(t,0.2,10.79)',
                                     'between(t,10.79,10.99)', 'gte(t,11)']):
        filters.append(f"drawbox=x=iw*0.35:y=ih*0.25:w=iw*0.3:h=ih*0.5:color=0x{colour}:t=fill:enable='{span}'")
    part = path.with_suffix('.part.mkv')
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', source,
                    '-f', 'lavfi', '-i', 'anullsrc=r=48000:cl=stereo:d=12', '-vf', ','.join(filters),
                    *video,
                    '-pix_fmt', 'yuv420p', '-c:a', 'flac', part], check=True)
    part.replace(path)


def colour_at(dc, point):
    pixel = gdi.GetPixel(dc, point.x, point.y)
    for index, colour in enumerate(COLOURS):
        if all(abs(((pixel >> (8 * i)) & 255) - value) < 35
               for i, value in enumerate(bytes.fromhex(colour))):
            return index
    return None


def measure(exe, film, data, resume, hardware, place):
    (data / 'settings.txt').write_text(f'hardware={"yes" if hardware else "no"}\nupdates=no\nsingle_window=no\n')
    if resume:
        (data / 'films.txt').write_text(f'{RESUME}\t0.0\t{film}\t12.0\n', encoding='utf-8')
    (data / 'window.txt').write_text('{} {} {} {} 0\n'.format(*place, *SIZE))
    point = W.POINT()
    startup = subprocess.STARTUPINFO()
    startup.dwFlags = subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow = 4  # SW_SHOWNOACTIVATE
    env = dict(os.environ, GLISSADE_DATA=str(data))
    process = None
    dc = user.GetDC(None)
    window = first = None
    raised = set()
    owner = W.DWORD()
    name = C.create_unicode_buffer(32)
    try:
        start = time.perf_counter()
        process = subprocess.Popen([exe, film], cwd=exe.parent, env=env, startupinfo=startup)

        @visit
        def find(handle, _):
            nonlocal window
            user.GetWindowThreadProcessId(handle, C.byref(owner))
            if owner.value == process.pid and user.IsWindowVisible(handle):
                rect = W.RECT()
                user.GetWindowRect(handle, C.byref(rect))
                if rect.right - rect.left > 500 and handle not in raised:
                    raised.add(handle)
                    point.x = (rect.left + rect.right) // 2
                    point.y = (rect.top + rect.bottom) // 2
                    user.SetWindowPos(handle, -1, 0, 0, 0, 0, 0x4013)  # Topmost, without activating or waiting.
                    # Another one shows the first picture until this one opens.
                    user.GetClassNameW(handle, name, 32)
                    if name.value != 'GlissadeCurtain':
                        window = handle
                        return False
            return True

        def on_top():
            user.GetWindowThreadProcessId(user.WindowFromPoint(point), C.byref(owner))
            return owner.value == process.pid

        while time.perf_counter() - start < 6:
            if not window:
                user.EnumWindows(find, 0)
            if process.poll() is not None:
                raise RuntimeError(f'{exe} exited early ({process.returncode})')
            if raised and on_top():
                colour = colour_at(dc, point)
                elapsed = (time.perf_counter() - start) * 1000
                if resume and colour == 0:
                    raise RuntimeError('Resume showed the beginning of the film.')
                if colour == (2 if resume else 0) and first is None:
                    first = elapsed
                if colour == (3 if resume else 1):
                    return (round(first, 1) if first is not None else None), round(elapsed, 1)
            time.sleep(.004)
        raise TimeoutError(f'No colour change for {exe}. Check the window position and occlusion.')
    finally:
        user.ReleaseDC(None, dc)
        if process is not None and process.poll() is None:
            if window and user.GetWindowThreadProcessId(window, C.byref(owner)) and owner.value == process.pid:
                user.PostMessageW(window, 0x10, 0, 0)
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


def record_launch(writer, run, exe, film, resume, hardware, place):
    """Retry a missed marker once. Keep every attempt in the report."""
    position = RESUME if resume else 0
    for attempt in (1, 2):
        with tempfile.TemporaryDirectory(dir=OUTPUT) as data:
            first, changed = measure(exe, film, Path(data), resume, hardware, place)
        motion = round(max(first, changed - CHANGE), 1) if first is not None else None
        status = 'ok' if first is not None else 'missed_initial_marker'
        writer.writerow([run, exe, position, first, changed, motion, attempt, status])
        if first is not None:
            return first, motion
        action = 'retrying' if attempt == 1 else 'skipping this sample'
        print(f'{exe} at {position}s, round {run}: missed the initial marker, {action}.', file=sys.stderr)
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('builds', nargs='+', type=Path)
    parser.add_argument('--rounds', type=int, default=8)
    parser.add_argument('--software', action='store_true', help='Disable hardware decoding in both builds.')
    parser.add_argument('--uhd', action='store_true', help='Use 4K30 HEVC instead of 1080p60 H.264.')
    parser.add_argument('--second-screen', action='store_true', help='Open the player on another screen than the main one.')
    args = parser.parse_args()
    builds = [exe.resolve(strict=True) for exe in args.builds]
    if len(set(builds)) != len(builds) or args.rounds < 1:
        parser.error('Choose distinct executables and at least one round.')
    user.SetProcessDpiAwarenessContext(C.c_void_p(-4))  # Match the player’s physical pixels.
    place = corner(args.second_screen)
    OUTPUT.mkdir(parents=True, exist_ok=True)
    mode = 'software' if args.software else 'default'
    name = 'uhd' if args.uhd else 'fhd'
    film = OUTPUT / f'{name}.mkv'
    if not film.is_file() or not film.stat().st_size:
        make_film(film, args.uhd)
    report = OUTPUT / f'{name}-{mode}.csv'
    cases = [(exe, resume) for exe in builds for resume in (False, True)]
    timings = {case: [] for case in cases}
    rng = random.Random(12)
    with report.open('w', newline='', encoding='utf-8-sig') as output:
        writer = csv.writer(output)
        writer.writerow(['round', 'executable', 'position_s', 'first_ms', 'change_ms', 'estimated_motion_ms',
                         'attempt', 'status'])
        for run in range(args.rounds + 1):
            # Reverse every second measured round to balance the order within pairs.
            if run == 0 or run % 2:
                rng.shuffle(cases)
            else:
                cases.reverse()
            for exe, resume in cases:
                result = record_launch(writer, run, exe, film, resume, not args.software, place)
                output.flush()
                if run and result is not None:
                    timings[exe, resume].append(result)
                time.sleep(.15)
    for (exe, resume), results in timings.items():
        label = f'{exe} ({"resume" if resume else "start"}, {len(results)}/{args.rounds} valid)'
        if results:
            first, motion = map(statistics.median, zip(*results))
            print(f'{label} first {first:.1f} ms, estimated motion {motion:.1f} ms')
        else:
            print(f'{label} no usable measurements')
    print(report)
    if not all(timings.values()):
        sys.exit('Some cases had no usable measurements. Keep the player unobstructed.')


if __name__ == '__main__':
    main()
