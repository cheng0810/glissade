"""Play generated videos in Glissade on an isolated desktop and check what it shows."""
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time

import background_run

ROOT = Path(__file__).resolve().parent
OUTPUT = ROOT / 'test-output'
# What `build.cmd gui-test` built last.
PROFILE = ROOT / 'target/self-test/profile.txt'
BUILT = ROOT / 'target/self-test' / (PROFILE.read_text() if PROFILE.exists() else 'quick')
MEDIA = OUTPUT / 'media'
# Windows open at once, because the computer is in use meanwhile.
AT_ONCE = max(1, min(3, (os.cpu_count() or 4) // 4))
# As in ui/main.slint.
HEIGHT, TITLE, BAR = 756, 32, 76
PLACE = '60 50 1100 700 0\n'

ASS = '''[Script Info]
ScriptType: v4.00+
PlayResX: 1280
PlayResY: 720

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV
Style: Default,Microsoft JhengHei UI,44,&H00FFFFFF,&H00000000,&H00000000,1,1,2,0,2,20,20,34

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:01:00.00,Default,,0,0,0,,湖面起霧了，我們再等一下。
Dialogue: 0,0:00:00.00,0:01:00.00,Default,,0,0,0,,{\\an5\\pos(640,200)}渡口
'''
LONG = 'The.Quiet.Lake.S01E03.The.Fog.Lifts.Slowly.2160p.WEB-DL.DDP5.1.HDR.H.265-GROUP'
SEVERAL = (('ara', ''), ('chi', 'Traditional'), ('cze', ''), ('dan', ''), ('dut', ''), ('eng', ''), ('eng', 'SDH'), ('fre', 'French'), ('ger', ''), ('jpn', ''), ('kor', ''), ('spa', ''))
FORMATS = (('a.3gp', 'mpeg4', 'aac'), ('b.asf', 'wmv2', 'wmav2'), ('c.mts', 'libx264', 'ac3'), ('d.ogv', 'libtheora', 'libvorbis'),
           ('e.rm', 'rv20', 'ac3'), ('f.rmvb', 'rv20', 'ac3'), ('g.vob', 'mpeg2video', 'ac3'))


def ffmpeg(*args):
    subprocess.run(['ffmpeg', '-v', 'error', '-y', *map(str, args)], check=True)


def make_media():
    MEDIA.mkdir(parents=True, exist_ok=True)
    (MEDIA / 'chapters.txt').write_text(
        ';FFMETADATA1\n' + ''.join(
            f'[CHAPTER]\nTIMEBASE=1/1\nSTART={a}\nEND={b}\ntitle={t}\n'
            for a, b, t in ((0, 11, '啟程'), (11, 34, '湖面'), (34, 60, '渡口'))), encoding='utf-8')
    plain = MEDIA / 'plain.mkv'
    jobs = []
    if not plain.exists():
        jobs.append(['-f', 'lavfi', '-i', 'color=0x24405c:s=1280x720:r=24:d=60', '-f', 'lavfi', '-i', 'sine=220:d=60',
                     '-i', MEDIA / 'chapters.txt', '-map_metadata', 2, '-map', 0, '-map', 1,
                     '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', plain])
    for name, size, codec in (('fhd60', '1920x1080', 'libx264'), ('uhd60', '3840x2160', 'libx265')):
        path = MEDIA / f'{name}.mkv'
        if not path.exists():
            jobs.append(['-f', 'lavfi', '-i', f'testsrc2=s={size}:r=60:d=12', '-c:v', codec, '-preset', 'ultrafast',
                         '-pix_fmt', 'yuv420p', path])
    # Red, then green from half way, to tell which part a preview shows.
    halves = MEDIA / 'halves.mkv'
    if not halves.exists():
        jobs.append(['-f', 'lavfi', '-i', 'color=red:s=1280x720:r=24:d=30', '-f', 'lavfi', '-i', 'color=lime:s=1280x720:r=24:d=30',
                     '-filter_complex', 'concat=n=2', '-c:v', 'libx264', '-preset', 'ultrafast', '-g', 48, '-pix_fmt', 'yuv420p', halves])
    for job in jobs:
        ffmpeg(*job)
    # One second to a picture, so that the first is easy to catch, and no 16:9.
    for name, colors in (('slow', []), ('hdr', ['-x265-params', 'log-level=error:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc'])):
        if not (MEDIA / f'{name}.mkv').exists():
            codec = ['-c:v', 'libx265', '-pix_fmt', 'yuv420p10le', *colors] if colors else ['-c:v', 'libx264', '-pix_fmt', 'yuv420p']
            ffmpeg('-f', 'lavfi', '-i', 'testsrc2=s=1000x700:r=1:d=20', *codec, '-preset', 'ultrafast', MEDIA / f'{name}.mkv')
    # Twelve chapters without names.
    parts = MEDIA / 'parts.mkv'
    if not parts.exists():
        marks = MEDIA / 'parts.txt'
        marks.write_text(';FFMETADATA1\n' + ''.join(f'[CHAPTER]\nTIMEBASE=1/1\nSTART={a}\nEND={a + 5}\n' for a in range(0, 60, 5)), encoding='utf-8')
        ffmpeg('-i', halves, '-i', marks, '-map_metadata', 1, '-c', 'copy', parts)
    # Red on the left and green on the right, filmed with a phone on its side.
    phone = MEDIA / 'phone.mp4'
    if not phone.exists():
        ffmpeg('-f', 'lavfi', '-i', 'color=red:s=640x720:r=24:d=20', '-f', 'lavfi', '-i', 'color=lime:s=640x720:r=24:d=20', '-filter_complex', 'hstack',
               '-c:v', 'libx264', '-preset', 'ultrafast', '-g', 48, '-pix_fmt', 'yuv420p', MEDIA / 'flat.mp4')
        ffmpeg('-display_rotation', 90, '-i', MEDIA / 'flat.mp4', '-c', 'copy', phone)
    series = MEDIA / 'series'
    series.mkdir(exist_ok=True)
    for number in (1, 2, 10):
        episode = series / f'ep {number}.mkv'
        if not episode.exists():
            ffmpeg('-f', 'lavfi', '-i', 'color=0x24405c:s=640x360:r=24:d=8', '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', episode)
    formats = MEDIA / 'formats'
    formats.mkdir(exist_ok=True)
    for name, codec, sound in FORMATS:
        if not (formats / name).exists():
            ffmpeg('-f', 'lavfi', '-i', 'testsrc=s=352x288:r=25:d=6', '-f', 'lavfi', '-i', 'sine=d=6:r=44100', '-ac', 2,
                   '-c:v', codec, '-c:a', sound, '-b:v', '800k', *(('-f', 'rm') if name.endswith('.rmvb') else ()), formats / name)
    srt = '1\n00:00:00,000 --> 00:01:00,000\n湖面起霧了，我們再等一下。\n'
    for name, extension, text in (('srt', 'srt', srt), ('ass', 'ass', ASS)):
        folder = MEDIA / name
        folder.mkdir(exist_ok=True)
        if not (folder / 'film.mkv').exists():
            shutil.copy(plain, folder / 'film.mkv')
        (folder / f'film.zh-TW.{extension}').write_text(text, encoding='utf-8')
        (folder / f'film.{extension}').write_text(text, encoding='utf-8')
        beside = folder / {'srt': 'Subs', 'ass': '字幕'}[name]
        beside.mkdir(exist_ok=True)
        (beside / f'film.en.{extension}').write_text(text, encoding='utf-8')
        (beside / f'unrelated.{extension}').write_text(text, encoding='utf-8')
        # Another film, so that the files above may belong to it.
        shutil.copy(series / 'ep 1.mkv', folder / 'another.mkv')
    inside = MEDIA / 'inside'
    (inside / 'subs').mkdir(parents=True, exist_ok=True)
    (inside / 'subs/2_English.srt').write_text(srt, encoding='utf-8')
    if not (inside / 'film.mkv').exists():
        ffmpeg('-i', series / 'ep 1.mkv', '-i', inside / 'subs/2_English.srt', '-c', 'copy', '-disposition:s:0', 0, '-metadata:s:s:0', 'language=jpn', inside / 'film.mkv')
    long = MEDIA / 'long'
    long.mkdir(exist_ok=True)
    shutil.copy(series / 'ep 1.mkv', long / f'{LONG}.mkv')
    for end in ('.srt', '.zh-TW.srt'):
        (long / f'{LONG}{end}').write_text(srt, encoding='utf-8')
    lines = MEDIA / 'lines'
    lines.mkdir(exist_ok=True)
    (lines / 'film.srt').write_text('1\n00:00:05,000 --> 00:00:06,500\n湖面起霧了。\n', encoding='utf-8')
    for name in ('film', 'other'):
        if not (lines / f'{name}.mkv').exists():
            shutil.copy(plain, lines / f'{name}.mkv')
    # Many subtitles in the film. Those of the first grow to two lines, and to one that has to be broken.
    several = MEDIA / 'several'
    several.mkdir(exist_ok=True)
    grows = '1\n00:00:00,000 --> 00:00:20,000\n湖面起霧了。\n\n2\n00:00:20,000 --> 00:00:40,000\n湖面起霧了，\n我們再等一下。\n\n3\n00:00:40,000 --> 00:01:00,000\n' + '湖面起霧了我們再等一下' * 5 + '\n'
    (several / 'grows.srt').write_text(grows, encoding='utf-8')
    (several / 'stays.srt').write_text('1\n00:00:00,000 --> 00:01:00,000\nThe fog is on the lake.\n', encoding='utf-8')
    if not (several / 'film.mkv').exists():
        texts = [option for language, title in SEVERAL for option in ('-i', several / ('grows.srt' if title == 'Traditional' else 'stays.srt'))]
        tags = [option for index, (language, title) in enumerate(SEVERAL)
                for option in (f'-metadata:s:s:{index}', f'language={language}', f'-metadata:s:s:{index}', f'title={title}', f'-disposition:s:{index}', 0)]
        ffmpeg('-i', plain, *texts, '-map', 0, *[option for index in range(len(SEVERAL)) for option in ('-map', index + 1)], '-c', 'copy', *tags, several / 'film.mkv')
        shutil.copy(several / 'film.mkv', several / 'other.mkv')
    for name, files in (('lone', ['2_English']), ('choice', ['2_English', '3_Dansk', '4_Suomi', '5_Norsk', '10_French'])):
        (MEDIA / name / 'subs').mkdir(parents=True, exist_ok=True)
        shutil.copy(series / 'ep 1.mkv', MEDIA / name / 'film.mkv')
        for file in files:
            (MEDIA / name / 'subs' / f'{file}.srt').write_text(srt, encoding='utf-8')


def make_thousand():
    """A folder with 1,000 films, which are one file with many names. Returns one from the middle."""
    folder = MEDIA / 'thousand'
    folder.mkdir(exist_ok=True)
    for number in range(1, 1001):
        film = folder / f'film {number}.mkv'
        if not film.exists():
            os.link(MEDIA / 'series/ep 1.mkv', film)
    return folder / 'film 300.mkv'


def play(name, video, speed_only=False, resume=None, mode=None, window=None, films=None, data=None, releases=None, executable=None, settings=None):
    folder = OUTPUT / name
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    # What Glissade remembers stays out of the user's own data.
    env = dict(os.environ, GLISSADE_TEST_OUTPUT=str(folder), GLISSADE_DATA=str(OUTPUT / (resume or data or name) / 'data'))
    if resume:
        env['GLISSADE_TEST_RESUME'] = '1'
    if mode:
        env[f'GLISSADE_TEST_{mode}'] = '1'
    if window:
        (folder / 'data').mkdir()
        (folder / 'data/window.txt').write_text(window)
    if films:
        (folder / 'data').mkdir(exist_ok=True)
        (folder / 'data/films.txt').write_text(films, encoding='utf-8')
    if settings:
        (folder / 'data').mkdir(exist_ok=True)
        (folder / 'data/settings.txt').write_text(settings, encoding='utf-8')
    if speed_only:
        env['GLISSADE_TEST_SPEED'] = '1'
    if releases:
        env['GLISSADE_TEST_RELEASES'] = releases
    executable = executable or BUILT / 'glissade.exe'
    background_run.run([executable, *([video] if video else [])], cwd=ROOT, env=env, timeout=90 if mode == 'LARGE' else 40)
    lines = (folder / 'report.txt').read_text(encoding='utf-8').splitlines()
    return dict(line.split('=', 1) for line in lines)


def releases(version, asked):
    """A server with a release whose installer never arrives."""
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            asked.append(self.path)
            if self.path == '/releases/latest':
                self.send_response(302)
                self.send_header('Location', f'http://127.0.0.1:{self.server.server_port}/releases/tag/v{version}')
                self.send_header('Content-Length', '0')
                self.end_headers()
                return
            name = f'Glissade-{version}-windows-x64-setup.exe'
            body = f'{"0" * 64}  {name}\r\n'.encode() if self.path.endswith('.txt') else bytes(100000)
            self.send_response(200)
            self.send_header('Content-Length', str(len(body) if self.path.endswith('.txt') else 10000000))
            self.end_headers()
            try:
                self.wfile.write(body)
                for _ in range(0 if self.path.endswith('.txt') else 90):
                    time.sleep(.1)
                    self.wfile.write(body)
            except OSError:
                pass

    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, f'http://127.0.0.1:{server.server_port}/releases'


def news(version='99.0.0', later='99.1.0'):
    """A new version is found, then known, then asked for again a day later, then followed by another."""
    built = BUILT
    # Beside its uninstaller Glissade is the installed edition.
    installed = OUTPUT / 'installed'
    shutil.rmtree(installed, ignore_errors=True)
    (installed / 'mpv').mkdir(parents=True)
    for file in ('glissade.exe', 'mpv/libmpv-2.dll'):
        shutil.copy(built / file, installed / file)
    (installed / 'unins000.exe').write_bytes(b'')
    film, first = MEDIA / 'srt/film.mkv', OUTPUT / 'news-data/data'
    shutil.rmtree(first.parent, ignore_errors=True)
    first.mkdir(parents=True)
    (first / 'settings.txt').write_text('updates=no\n')
    # The page of the latest release is asked for once by each run, or not at all.
    asked = {name: [] for name in ('news', 'known', 'day', 'later', 'untold')}
    servers = {name: releases(later if name in ('later', 'untold') else version, asked[name]) for name in asked}

    def run(name, mode, data, **how):
        report = play(name, film, mode=mode, data=data, releases=servers[name.removeprefix('news-')][1], **how)
        return dict(report, asked=asked[name.removeprefix('news-')].count('/releases/latest'))

    def after(name, **how):
        """Another start with what the first one left. Without its film, which would say where it goes on."""
        data = OUTPUT / f'news-data-{name}/data'
        shutil.rmtree(data.parent, ignore_errors=True)
        shutil.copytree(first, data, ignore=shutil.ignore_patterns('films.txt'))
        if name in ('day', 'later'):
            (data / 'update/seen.txt').write_text(f'{int(time.time()) - 90000}\t{version}\n')
        if name == 'untold':
            # Closed before there was a good moment for the message.
            (data / 'update/announced.txt').unlink()
        return run(f'news-{name}', 'KNOWN', data.parent.name, **how)

    installed = installed / 'glissade.exe'
    try:
        reports = {'news': run('news', 'NEWS', 'news-data', executable=installed), 'told': (first / 'update/announced.txt').read_text().strip()}
        with ThreadPoolExecutor(2) as pool:
            later_runs = {name: pool.submit(after, name, **({'executable': installed} if name == 'untold' else {})) for name in ('known', 'day', 'later', 'untold')}
        return reports | {f'news-{name}': run.result() for name, run in later_runs.items()}
    finally:
        for server, _ in servers.values():
            server.shutdown()


def check_news(reports, failures):
    first = reports['news']
    point = lambda key: tuple(map(float, first[key].split(',')))
    # Near #ffcf86, on whichever background.
    near = lambda color: all(abs(one - other) < 30 for one, other in zip(color, (255, 207, 134)))
    gold = lambda name, key='dot': near(pixel(OUTPUT / f'news/{name}.ppm', *point(key)))
    offer = '[有新版 99.0.0|更新]'
    check(first['off'] == '0 [] []' and not gold('off'), f"turned off, nothing is said of a new version {first['off']}", failures)
    check(first['full'] == '1 [更新到 99.0.0…] []' and first['full.told'] == 'false' and gold('full', 'full.dot') and not gold('rested', 'full.dot'),
          f"in full screen only the dot shows, and leaves with the bar {first['full']}", failures)
    check(first['message'].endswith(offer) and reports['told'] == '99.0.0', f"the message follows in the window {first['message']}", failures)
    x, y = point('message.at')
    check(x > .6 and TITLE / HEIGHT < y < .1, f'at the upper right below the title bar {x, y}', failures)
    check(first['covered'].endswith(' []') and first['stays'].endswith(offer) and first['left'].endswith(' []'),
          f"it waits out full screen, stays ten seconds and leaves {first['covered'], first['stays'], first['left']}", failures)
    check(all(gold(name) for name in ('message', 'left', 'menu', 'downloading', 'settings', 'stopped', 'on-again')), 'the dot stays on the gear', failures)
    check(first['downloading'].startswith('2 [取消下載 99.0.0] [正在下載 99.0.0|取消]'), f"the first entry of the menu downloads it {first['downloading']}", failures)
    check(first['settings'].startswith('2 ') and first['stopped'] == '1 [更新到 99.0.0…] []', f"the first row of the settings goes on with that {first['stopped']}", failures)
    check(first['switched-off'] == '0 [] []' and not gold('switched-off') and first['on-again'] == '1 [更新到 99.0.0…] []',
          f"the switch takes all of it away and brings it back in silence {first['switched-off'], first['on-again']}", failures)
    check(float(first['part']) > 0 == float(first['part.after']), f"and stops a download {first['part'], first['part.after']}", failures)
    known, day, later, untold = (reports[f'news-{name}'] for name in ('known', 'day', 'later', 'untold'))
    check((known['news'], known['asked']) == ('1 [下載 99.0.0…] [|]', 0) and (day['news'], day['asked']) == ('1 [下載 99.0.0…] [|]', 1),
          f"the same version is announced once, also after a day {known['news'], day['news'], day['asked']}", failures)
    check(later['news'] == '1 [下載 99.1.0…] [有新版 99.1.0|下載]', f"the next one is announced again, and the portable edition downloads by hand {later['news']}", failures)
    check((untold['news'], untold['asked']) == ('1 [更新到 99.0.0…] [有新版 99.0.0|更新]', 0), f"one not yet announced is so after the next start {untold['news']}", failures)


def check_quick(quick, usual, failures):
    """The processor decodes a light first film, and a heavier one gets the graphics card back."""
    decoder = lambda report, key: report[key].split(' ')[0]
    if 'NVIDIA' in quick['renderer'] and (os.cpu_count() or 1) >= 6:
        check(decoder(quick, 'light') in ('', 'no') and ' no ' in quick['light'], f"a light film starts on the processor [{quick['light']}]", failures)
        check(decoder(usual, 'light') not in ('', 'no'), f"but not when that is turned off [{usual['light']}]", failures)
        # Without `-copy` the picture stays on the graphics card.
        check(decoder(quick, 'heavy') == decoder(usual, 'heavy') == 'nvdec', f"a heavy film plays on the graphics card [{quick['heavy']}]", failures)
        check(decoder(quick, 'again') == 'nvdec', f"which then stays in use [{quick['again']}]", failures)
    for name, report in (('quick', quick), ('usual', usual)):
        at = [float(report[f'{key}.position']) for key in ('light', 'heavy', 'again')]
        check(report['heavy.loaded'] == 'true' and not report['heavy.notice'] and 6 < at[1] < 8.5 and 0 < at[2] < 3,
              f'{name}: the next films play, from where they stopped {at}', failures)
        # The light film is of one color.
        plain = [max(abs(a - b) for a, b in zip(pixel(OUTPUT / name / f'{key}.ppm', .5, .4), (36, 64, 92))) < 8 for key in ('light', 'heavy', 'again')]
        check(plain == [True, False, True], f'{name}: and show their pictures {plain}', failures)


def hand_over():
    """Opens a second video while the first plays, which must end up in the same window."""
    ready = OUTPUT / 'single/ready'
    ready.unlink(missing_ok=True)
    with ThreadPoolExecutor(1) as pool:
        first = pool.submit(play, 'single', MEDIA / 'series/ep 1.mkv', mode='SINGLE', window='60 50 1100 700 0\n')
        while not ready.exists() and not first.done():
            time.sleep(.05)
        env = dict(os.environ, GLISSADE_DATA=str(OUTPUT / 'single/data'))
        start = time.perf_counter()
        background_run.run([BUILT / 'glissade.exe', MEDIA / 'series/ep 2.mkv'], cwd=ROOT, env=env, timeout=4)
        seconds = time.perf_counter() - start
        return first.result(), seconds


def first_picture(name, film, films='', window=''):
    """What the window shows of a film before the player is ready, and what the player shows first."""
    folder = OUTPUT / 'first' / name
    shutil.rmtree(folder, ignore_errors=True)
    (folder / 'data').mkdir(parents=True)
    (folder / 'data/films.txt').write_text(films, encoding='utf-8')
    if window:
        (folder / 'data/window.txt').write_text(window)
    env = dict(os.environ, GLISSADE_TEST_LAUNCH=str(folder / 'times.txt'), GLISSADE_TEST_CANVAS=str(folder), GLISSADE_DATA=str(folder / 'data'))
    background_run.run([BUILT / 'glissade.exe', film], cwd=ROOT, env=env, timeout=40)
    canvas = lambda kind: (folder / f'{kind}.ppm').read_bytes().split(b'\n', 3)[1:] if (folder / f'{kind}.ppm').exists() else None
    return canvas('still'), canvas('film'), canvas('curtain')


def picture_difference(first, second):
    """Mean channel difference on a sample of the two canvases."""
    if not first or not second or first[0] != second[0] or len(first[2]) != len(second[2]):
        return 255
    a, b = first[2][::7], second[2][::7]
    return sum(abs(x - y) for x, y in zip(a, b)) / len(a) if a else 255


def white_rows(path, top, bottom):
    """The first and last row between two parts of the height that hold white text."""
    with open(path, 'rb') as file:
        assert file.readline() == b'P6\n'
        width, height = map(int, file.readline().split())
        file.readline()
        pixels = file.read()
    rows = [y for y in range(int(height * top), int(height * bottom))
            if b'\xff\xff\xff\xff\xff\xff' in pixels[(y * width + width // 5) * 3:(y * width + width * 4 // 5) * 3]]
    return (rows[0], rows[-1], height) if rows else None


def pixel(path, x, y):
    with open(path, 'rb') as file:
        file.readline()
        width, height = map(int, file.readline().split())
        file.readline()
        pixels = file.read()
    at = (int(height * y) * width + int(width * x)) * 3
    return tuple(pixels[at:at + 3])


def check(condition, message, failures):
    print(('ok    ' if condition else 'FAIL  ') + message)
    if not condition:
        failures.append(message)


def check_view(view, again, failures):
    spot = lambda name, x: pixel(OUTPUT / f'view/{name}.ppm', x, .55)
    red = lambda color: color[0] > 200 and color[1] < 50
    check(view['beside.view'] == '5 true 4', f"the picture has a list in the menu {view['beside.view']}", failures)
    check(view['usual'].endswith(' 0 0') and view['turned'].endswith(' 90 90') and red(spot('turned', .62)) and spot('turned', .9) == (0, 0, 0),
          f"a film is turned at once {view['turned']}", failures)
    width, height = map(int, view['preview'].split(' ')[1].split('x'))
    check(view['preview'].startswith('true') and width < height, f"and so are its previews {view['preview']}", failures)
    check(view['filled'].split()[1].startswith('1') and red(spot('filled', .97)), f"filling leaves no black borders {view['filled']}", failures)
    check(view['reset'] == view['usual'], f"one press takes everything back {view['reset']}", failures)
    check(view['adjusted'].endswith(' 0 0') and float(view['adjusted'].split()[2]) == -1 and spot('adjusted', .8) == (0, 0, 0) and red(spot('adjusted', .62)),
          f"proportions and size change {view['adjusted']}", failures)
    kept = (OUTPUT / 'view/data/films.txt').read_text(encoding='utf-8').strip()
    check(kept.endswith('\t0 1 1.0 1'), f'the film keeps it {kept[-30:]}', failures)
    check(again['video-rotate'] == '90' and float(again['panscan']) == 1, 'and is shown so the next time', failures)


def check_mini(mini, failures):
    state = lambda name: mini[name].split()
    numbers = lambda name: list(map(int, state(name)[2:]))
    ratio = lambda name: numbers(name)[0] / numbers(name)[1]
    check(state('before') == 'false false 1100 700 60 50'.split() and state('small')[:2] == ['true', 'true'] and numbers('small')[0] < 700 and abs(ratio('small') - 16 / 9) < .01,
          f"the small window has the shape of the film and stays above {mini['small']}", failures)
    check(mini['paused'] == 'true' and abs(float(mini['sought']) - 45) < 2, f"its buttons and timeline work {mini['sought']}", failures)
    line, above = pixel(OUTPUT / 'mini/resting.ppm', .3, .995), pixel(OUTPUT / 'mini/resting.ppm', .3, .9)
    check(line != above and above[1] > 200 and above[0] < 50, f'at rest only a thin line shows {line, above}', failures)
    left, top, right, bottom = map(int, mini['dragged'].strip('[]').split(','))
    check(right - left == 640 and abs((right - left) / (bottom - top) - 16 / 9) < .01, f"it keeps that shape while an edge is dragged {mini['dragged']}", failures)
    small, turned = numbers('small'), numbers('turned')
    check(abs(ratio('turned') - 9 / 16) < .01 and abs(small[0] + small[2] - turned[0] - turned[2]) <= 1 and abs(small[1] + small[3] - turned[1] - turned[3]) <= 1,
          f"and its corner when the film is turned {mini['turned']}", failures)
    check(state('back') == state('again') == state('before'), f"the usual window returns to its place {mini['back'], mini['again']}", failures)
    check(mini['full'] == 'true' and state('from-full')[:2] == ['true', 'true'] and numbers('from-full') == numbers('small'), f"it also opens from full screen, where it was {mini['from-full']}", failures)
    check(state('settings')[0] == 'false' and mini['open'] == 'true', 'the settings open in the usual window', failures)
    check((OUTPUT / 'mini/data/window.txt').read_text().split() == '60 50 1100 700 0'.split() and (OUTPUT / 'mini/data/mini.txt').exists(), 'both places are kept', failures)


def check_list(first, again, outside, kept, folder, still, failures):
    names = lambda text: [' '.join(row.split(' ')[:2]) if row.startswith('ep') else row.split(' ')[0] for row in text.split('|')]
    state = lambda report, key: report[f'{key}.state'].split(' ')
    check(state(first, 'closed')[:3] == ['false', '-1', 'false'] or state(first, 'closed')[0] == 'false', 'the list is closed at first', failures)
    check(first['folder'] == 'ep 1.mkv 0:08|ep 2.mkv 0:08|ep 10.mkv 0:08' and state(first, 'folder')[:3] == ['true', '0', 'false'],
          f"it shows the folder, with pictures and lengths [{first['folder']}] {first['folder.state']}", failures)
    check(names(first['moved']) == ['ep 10.mkv', 'ep 1.mkv', 'ep 2.mkv'] and state(first, 'moved')[1:3] == ['1', 'true'] and first['still'].endswith('ep 1.mkv'),
          f"dragging changes the order while the film plays on [{first['moved']}] {first['moved.state']}", failures)
    check(names(first['added']) == ['ep 10.mkv', 'ep 1.mkv', 'ep 2.mkv', 'phone.mp4'] and first['added'].endswith('0:20'), f"other videos are added once [{first['added']}]", failures)
    check(names(first['removed']) == ['ep 10.mkv', 'ep 1.mkv', 'phone.mp4'] and (MEDIA / 'series/ep 2.mkv').exists(), f"the cross takes one off the list only [{first['removed']}]", failures)
    check(first['name'] == 'phone.mp4' and state(first, 'followed')[1] == '2' and 'ep 1.mkv 0:08 seen' in first['followed'], f"the list goes on by itself and shows what was seen [{first['followed']}]", failures)
    check(state(first, 'chosen')[1:5] == ['0', 'true', 'false', 'true'], f"a press plays another {first['chosen.state']}", failures)
    check(state(first, 'from-menu')[0] == 'true' and first['escaped'] == 'true', 'the right-click menu opens it and Escape closes it', failures)
    check(names(again['again']) == names(first['removed']) and state(again, 'again')[1:3] == ['2', 'true'], f"it is found again the next time [{again['again']}]", failures)
    check(state(again, 'before')[:3] == ['false', '2', 'true'], f"and known as arranged before it opens {again['before.state']}", failures)
    check(state(outside, 'again')[2] == 'false' and 'plain.mkv' in outside['again'] and kept, f"a film that is not on it shows its folder, and the list stays {outside['again.state']}", failures)
    check(folder == {'rows': 'ep 1.mkv|ep 2.mkv|ep 10.mkv', 'own': 'false'} and not still, f'one press goes back to the folder {folder}', failures)


def check_large(report, failures):
    check(report['closed.rows'] == '0' and report['view.ready'] == 'true', f"a closed list makes no rows, and an open one of 1,000 films finds its pictures {report['closed.rows'], report['view.ready']}", failures)
    check((report['arrive.written'], report['moved'], report['gone']) == ('40', '3', '3'), f"a picture changes the row of its own film alone, also after sorting {report['arrive.written'], report['moved'], report['gone']}", failures)
    kept, pictures, latest = map(int, report['kept'].split())
    check(kept == 8 and pictures == 300 and latest == 41, f"the pictures in view stay when others have to leave {report['kept']}", failures)
    # 999 of a minute, and the one that plays.
    check(report['total'].startswith('1000 ') and '16' in report['total'] and '39' in report['total'], f"the total is there once every length is {report['total']}", failures)
    check((report['reopened'], report['reopened.name'], report['closed.now']) == ('1', 'true', '1'), f"opened again, the list shows what changed meanwhile {report['reopened'], report['closed.now']}", failures)
    check(report['lengthened'].startswith('1:01:01 ') and '40' in report['lengthened'], f"the length of the film that plays reaches its row and the total {report['lengthened']}", failures)
    check(int(report['asked']) >= 5, f"pictures go on loading after another film was chosen, {report['asked']} wait", failures)
    height, rows, without = report['tall'].split()
    check(int(rows) > 24 and without == '0', f"a very tall window has pictures down to its last row {report['tall']}", failures)


def check_button(report, failures):
    shown = {name: report[name].split(' ') for name in report if len(report[name].split(' ')) == 3}
    is_there = lambda *names: [shown[name][0] for name in names]
    room = lambda name: float(shown[name][1])
    check(is_there('several', 'one', 'again', 'single') == ['true', 'false', 'true', 'false'], f"the bar has a button for the list of a folder with several films {shown}", failures)
    check(is_there('held', 'held-one') == ['true', 'false'] and room('held') == room('over') and room('held-one') == room('over-one') and [shown[name][2] for name in ('held', 'held-one')] == ['1', '3'],
          'which neither comes nor goes under the pointer', failures)
    check(is_there('added', 'removed') == ['true', 'false'], 'and follows what is added and taken off', failures)
    check(all(shown[name][0] == 'true' and room(name) >= 228 for name in ('narrow', 'narrow-play', 'narrow-en', 'frames')), f"the narrowest window has room for everything, also with the pointer on the play button {[shown[name] for name in ('narrow', 'narrow-play', 'narrow-en', 'frames')]}", failures)

    narrow, wide = report['steady'].split()
    check(narrow == wide, f"nothing beside the time moves when its digits change {report['steady']}", failures)
    check((report['covered'], report['tabbed']) == ('false', 'true 0'), f"what is under the buttons there takes no press, and Tab still reaches it {report['covered'], report['tabbed']}", failures)


def check_jump(report, failures):
    at = {key: float(report[key].split(' ')[0]) for key in report if key[0].isalpha() and report[key].split(' ')[0].replace('.', '', 1).isdigit()}
    near = lambda key, time: abs(at[key] - time) < .6
    said = lambda key, *words: report[key].split(' ', 1)[1] in words
    check(near('half', 30) and said('half', '50%') and near('start', 0), f"digits go to tenths of the film {report['half'], report['start']}", failures)
    check(near('back', 6) and said('back', '回到 0:06', 'Back to 0:06') and near('again', 30), f"Backspace goes back, and once more returns {report['back'], report['again']}", failures)
    check(near('dragged', 50) and near('before-drag', 30), f"a drag counts as one jump {report['dragged'], report['before-drag']}", failures)
    check(near('past-step', 50) and near('past-repeat', 40), f"short steps and the repeated part count as none {report['past-step'], report['past-repeat']}", failures)
    check(near('no-length', 40), f"nothing happens while the length is unknown {report['no-length']}", failures)
    check(near('given', 0) and near('own-key', 0) and report['muted'] == 'yes' and near('other-key', 54), f"a digit that was given to an action does only that {report['given'], report['own-key'], report['other-key']}", failures)
    check(at['new-film'] < 3 and said('new-film', '還沒有跳轉', 'No jump to undo'), f"another film begins without a jump {report['new-film']}", failures)
    (x, room, left), (after, room_after, left_after) = (report[key].split(' ') for key in ('total', 'left'))
    # The bar alone, as the hint at the top may still be leaving.
    texts = [(OUTPUT / f'jump/{name}.ppm').read_bytes()[-1440 * 3 * 100:] for name in ('total', 'left', 'length')]
    check((x, room) == (after, room_after) and left == left_after == '−1:00' and report['left-later'] == '−0:20' and texts[0] == texts[2] != texts[1], f"the time left takes the place of the length, and nothing moves {report['total'], report['left']}", failures)
    check('time_left=yes\n' in (OUTPUT / 'jump/data/settings.txt').read_text(encoding='utf-8'), 'and stays chosen', failures)


def check_repeat(report, failures):
    notes = {name: value.split(' ') for name, value in report.items() if len(value.split(' ')) == 5}
    marks = lambda name: [round(float(value), 1) for value in notes[name][:2]]
    at = lambda name: float(notes[name][4])
    looped = lambda name: 'no' not in notes[name][2:4]
    check(marks('line') == [5, 6.5] and looped('line') and all(4.9 <= at(name) <= 6.6 for name in ('line', 'once', 'twice')),
          f"the menu repeats the line that is spoken {marks('line'), at('line'), at('once'), at('twice')}", failures)
    check(marks('wider') == [4.5, 7.5], f"both ends move by half seconds {marks('wider')}", failures)
    check(marks('ended-line') == [5, 6.5] and round(marks('silent')[1] - marks('silent')[0], 1) == 10 and 20 <= marks('silent')[0] < 21,
          f"a line that just ended counts, and without one ten seconds repeat {marks('ended-line'), marks('silent')}", failures)
    near = lambda name, *wanted: all(abs(one - other) < .3 for one, other in zip(marks(name), wanted))
    check(near('longer', marks('silent')[0], 40) and near('later', 35, 40) and 35 <= at('later') < 36, f"both marks can be dragged, and a new beginning plays at once {notes['longer']} {notes['later']}", failures)
    check(35 <= at('again') < 37.5 and report['ended'] == 'false', f"it repeats from the end of the film too {at('again')}", failures)
    check(near('short', 59.5, 60), f"the marks do not pass each other {marks('short')}", failures)
    check(all(marks(name) == [-60, -60] and not looped(name) for name in ('closed', 'off', 'other')), 'the cross, the key and another film end it', failures)
    frames = {name: report[name].split(' ') for name in ('frames', 'next', 'back', 'held', 'played', 'ended-frames')}
    time = lambda name: float(frames[name][2])
    check(all(frames[name][:2] == ['true', 'yes'] for name in ('frames', 'next', 'back', 'held')) and .02 < time('next') - time('frames') < .06
          and abs(time('back') - time('frames')) < .01 and time('held') - time('back') > .15, f'single frames go forward, back, and on while the button is held {frames}', failures)
    check(frames['played'][:2] == ['false', 'no'] and frames['ended-frames'][:2] == ['false', 'yes'], 'playing or the cross takes their buttons away', failures)


def check_dual(dual, failures):
    shown = {name: dual[f'{name}.shown'] for name in ('before', 'both', 'swapped', 'other', 'again', 'single', 'off')}
    check(dual['before.listed'] == '繁體中文 1|English +|English SDH+|Dansk +|Deutsch +' and dual['before.folded'].startswith('Español +|Français +'),
          f"a long list folds the languages that the user hardly needs [{dual['before.listed']}] [{dual['before.folded']}]", failures)
    check(shown == {'before': '2 no', 'both': '2 6', 'swapped': '6 2', 'other': '6 no', 'again': '6 2', 'single': '6 no', 'off': 'no no'},
          f'a second one shows, changes places, belongs to its film and goes {shown}', failures)
    check(dual['both.listed'].startswith('繁體中文 1|English 2|') and dual['unfolded'] == 'true', f"the list marks both and unfolds [{dual['both.listed']}]", failures)
    blocks = {}
    for name in ('both', 'two-lines', 'broken', 'large', 'lifted'):
        # Rows of white on the left of the menu, joined to blocks: the second, a gap, the first.
        with open(OUTPUT / f'dual/{name}.ppm', 'rb') as file:
            file.readline()
            width, height = map(int, file.readline().split())
            file.readline()
            pixels = file.read()
        rows = [y for y in range(int(height * .4), int(height * .89)) if b'\xff\xff\xff\xff\xff\xff' in pixels[(y * width + width // 4) * 3:(y * width + width * 3 // 4) * 3]]
        joined = []
        for y in rows:
            if joined and y - joined[-1][1] <= 3:
                joined[-1][1] = y
            else:
                joined.append([y, y])
        blocks[name] = [end - start for start, end in joined if end - start > 5]
    check([len(blocks[name]) for name in ('both', 'two-lines', 'broken', 'large')] == [2, 3, 3, 4], f'the second stays clear above every line of the first {blocks}', failures)
    check(float(dual['both.at']) > float(dual['two-lines.at']) == float(dual['broken.at']) > float(dual['large.at']) and float(dual['lifted.at']) < float(dual['broken.at']) - 5,
          f"and moves up with it {[dual[f'{name}.at'] for name in blocks]}", failures)


def main():
    make_media()
    failures = []
    # Of three films, the latest is gone. The second was written before lengths were kept.
    films = '30.0\t0.0\tC:\\gone.mkv\t60.0\n' + ''.join(
        f'{at}\t0.0\t{MEDIA / place}{length}\n' for at, place, length in ((20.0, 'srt/film.mkv', '\t60.0'), (15.0, 'halves.mkv', '')))
    # As Glissade writes them, whichever Python this is.
    films = films.replace('/', '\\')
    slow = MEDIA / 'slow.mkv'

    many = MEDIA / 'many'
    many.mkdir(exist_ok=True)
    for number in range(1, 15):
        copy = many / f'第 {number} 集　{"湖畔的早晨和一段很長的旅程紀錄" if number % 4 == 0 else "湖畔"}.mkv'
        if not copy.exists():
            shutil.copy(MEDIA / 'series/ep 1.mkv', copy)

    def playlist():
        first, other = MEDIA / 'series/ep 1.mkv', MEDIA / 'phone.mp4'
        return (play('list', first, mode='LIST'), play('list-again', other, mode='LISTED', data='list'),
                play('list-outside', MEDIA / 'plain.mkv', mode='LISTED', data='list'), (OUTPUT / 'list/data/playlist.txt').exists(),
                play('list-folder', first, mode='FOLDER', data='list'), (OUTPUT / 'list/data/playlist.txt').exists())

    def and_again(name, film, **how):
        """The second run finds what the first has kept."""
        return play(name, film, **how), play(f'{name}-again', film, resume=name)

    with ThreadPoolExecutor(AT_ONCE) as pool:
        # The longest first, so that none is left over at the end.
        srt = pool.submit(and_again, 'srt', MEDIA / 'srt/film.mkv')
        ass = pool.submit(play, 'ass', MEDIA / 'ass/film.mkv')
        keyboard = pool.submit(play, 'keyboard', MEDIA / 'srt/film.mkv', mode='KEYBOARD')
        mini = pool.submit(play, 'mini', MEDIA / 'halves.mkv', mode='MINI', window='60 50 1100 700 0\n')
        listed = pool.submit(playlist)
        long_list = pool.submit(play, 'list-long', many / '第 9 集　湖畔.mkv', mode='LONG')
        large = pool.submit(play, 'list-large', make_thousand(), mode='LARGE')
        dual = pool.submit(play, 'dual', MEDIA / 'several/film.mkv', mode='DUAL')
        repeat = pool.submit(play, 'repeat', MEDIA / 'lines/film.mkv', mode='REPEAT')
        offered = pool.submit(play, 'button', MEDIA / 'series/ep 1.mkv', mode='BUTTON')
        jump = pool.submit(play, 'jump', MEDIA / 'srt/film.mkv', mode='JUMP')
        view = pool.submit(and_again, 'view', MEDIA / 'halves.mkv', mode='VIEW')
        heavy = str(MEDIA / 'uhd60.mkv')
        quick = pool.submit(play, 'quick', MEDIA / 'plain.mkv', mode='QUICK', films=f'6.0\t0.0\t{heavy}\t12.0\n')
        usual = pool.submit(play, 'usual', MEDIA / 'plain.mkv', mode='QUICK', films=f'6.0\t0.0\t{heavy}\t12.0\n', settings='quick=no\n')
        chosen = pool.submit(play, 'settings', MEDIA / 'srt/film.mkv', mode='SETTINGS')
        start = pool.submit(play, 'start', None, mode='START', films=films)
        formats = pool.submit(play, 'formats', MEDIA / 'formats' / FORMATS[0][0], mode='FORMATS')
        single = pool.submit(hand_over)
        dialog = pool.submit(play, 'dialog', MEDIA / 'plain.mkv', mode='DIALOG')
        series = pool.submit(play, 'series', MEDIA / 'series/ep 1.mkv', mode='SERIES', window='60 50 1100 700 1\n')
        parts = pool.submit(play, 'chapters', MEDIA / 'parts.mkv', mode='CHAPTERS')
        halves = pool.submit(play, 'halves', MEDIA / 'halves.mkv', mode='PREVIEW')
        names = pool.submit(play, 'names', MEDIA / f'long/{LONG}.mkv', mode='NAMES')
        wheel = pool.submit(play, 'wheel', MEDIA / 'halves.mkv', mode='WHEEL')
        phone = pool.submit(play, 'phone', MEDIA / 'phone.mp4', mode='PHONE')
        told = pool.submit(news)
        lone, choice, inside = (pool.submit(play, name, MEDIA / name / 'film.mkv', mode='LONE') for name in ('lone', 'choice', 'inside'))
        beginning = pool.submit(first_picture, 'slow', slow)
        hdr_picture = pool.submit(first_picture, 'hdr', MEDIA / 'hdr.mkv', window=PLACE)
    first, again = srt.result()
    reports = {'srt': first, 'ass': ass.result()}
    report = halves.result()
    picture = OUTPUT / 'halves/preview.ppm'
    point = lambda report, key: tuple(map(float, report[key].split(',')))
    preview = pixel(picture, *point(report, 'preview-point'))
    check(report['previewed'] == 'true' and preview[1] > 200 and preview[0] < 50, f'the preview shows the later part {preview}', failures)
    # In a window the red video fills exactly what the title bar and the controls leave.
    red = [pixel(picture, x, y / HEIGHT) for x, y in ((.003, TITLE + 2), (.997, TITLE + 2), (.003, HEIGHT - BAR - 12), (.5, HEIGHT / 2))]
    check(all(r > 200 and g < 50 for r, g, _ in red), f'the video reaches the title bar and the controls {red}', failures)
    dark = [pixel(picture, .5, y / HEIGHT) for y in (TITLE - 4, HEIGHT - BAR + 14, HEIGHT - 2)]
    check(all(40 < r < 200 and g < 50 for r, g, _ in dark), f'the bars take a darker shade of it {dark}', failures)
    check(report['preview-left'] == 'true', 'the preview leaves with the pointer', failures)
    for name, report in reports.items():
        number = lambda key: float(report[key])
        expect = lambda condition, message: check(condition, f'{name}: {message}', failures)
        expect(report['docked.shown'] == 'true' and number('docked.sub-pos') == 100, 'controls stay in a window, and subtitles stay down')
        volume = [key for key in report if key.startswith('volume.') and report[key] != 'true']
        expect(not volume, f'the volume unfolds under the pointer {volume}')
        hints = [''.join(filter(str.isdigit, report[f'hint.{key}'])) for key in ('volume', 'forward', 'back')]
        expect(hints == ['95', '20', '10'] and report['hint.left'] == 'true', f'keys say what they did, and add up {hints}')
        x, y = point(report, 'hint.corner')
        expect(x > .8 and y < .15 and report['hint.aside'] == report['hint.play'] == 'true', f'hints keep to the corner {x, y}, playing and pausing to the middle')
        expect(report['docked-paused.playing'] == 'false', 'the docked play button pauses')
        expect(report['hidden.shown'] == 'false' and number('hidden.sub-pos') == 100, 'subtitles are down without controls')
        expect(report['shown.shown'] == 'true' and number('shown.sub-pos') < 95, 'subtitles are up with controls')
        expect(number('shown.sub-pos') < number('moving.sub-pos') < 100, 'the move is animated')
        expect(report['idle.shown'] == 'false' and number('idle.sub-pos') == 100, 'both return when idle')
        expect(report['resting.shown'] == 'true', 'the pointer on the controls keeps them')
        expect(report['paused.playing'] == 'false' and report['paused.shown'] == 'true', 'the play button pauses and keeps the controls')
        expect(report['resumed.playing'] == 'true', 'the space key resumes')
        expect(abs(number('sought.position') - number('duration') / 2) < 1.5, 'seeking goes to the middle')
        expect(report['menu.shown'] == 'true', 'an open menu keeps the controls')
        expect(report['subtitles-off'] == 'true', 'subtitles turn off')
        expect(report['double-click.fullscreen'] == 'true' and report['double-click.playing'] == 'true',
               'a double-click fills the screen and keeps playing')
        expect(report['escape.fullscreen'] == 'false', 'Escape leaves full screen')
        expect(report['escape.shown'] == 'true' and number('escape.sub-pos') == 100, 'the controls dock again')
        top = point(report, 'panel')[1]
        folder = OUTPUT / name
        low = white_rows(folder / 'hidden.ppm', .5, 1)
        docked = white_rows(folder / 'docked.ppm', .5, 1 - (BAR + 8) / HEIGHT)
        expect(docked and docked[1] < docked[2] * (1 - BAR / HEIGHT) - 4, f'docked controls leave subtitles clear {docked}')
        # Above the panel only: the panel has white text of its own.
        high = white_rows(folder / 'shown.ppm', .5, top)
        expect(low and low[1] > low[2] * .9, f'subtitles sit near the bottom {low}')
        expect(high and high[1] < high[2] * top - 4, f'subtitles are clear of the panel {high}')
        expect(low and high and abs((low[1] - low[0]) - (high[1] - high[0])) <= 2, 'the whole line moved')
        if name == 'ass':
            signs = [white_rows(folder / f'{state}.ppm', .15, .45) for state in ('hidden', 'shown')]
            expect(signs[0] and signs[0] == signs[1], f'a positioned sign stays where it is {signs}')
        expect(number('menu.delay') == .2 and abs(number('menu.scale') - 1.1) < .001, 'the menu changes the size and delay of subtitles')
        expect(report['chapters'] == '3' and report['chapter.now'] == '1' and 11 <= number('chapter.position') < 12.5 and report['chapter.playing'] == 'true' and report['chapter.menu'] == '0',
               f"a press on a chapter plays from its beginning {report['chapter.position']}")
        expect(report['context.open'] == 'true' and (number('context.x'), number('context.y')) == (400, 60), 'the right-click menu opens at the pointer')
        expect(number('moved.x') == 400 and 60 < number('moved.y') < 300, f"without room it moves up only as far as it must {report['moved.y']}")
        expect(report['context.closed'] == 'true', 'Escape closes it')
        expect(report['low'] == 'true', 'it stays off the controls, and so stays glass')
        kind = name.upper()
        expect(sorted(report['subtitle.names'].split(', ')) == sorted(f'film{end}.{name}' for end in ('', '.en', '.zh-TW')), f"subtitle files show their names [{report['subtitle.names']}]")
        lists = {key: report[f'beside.{key}'] for key in ('subtitles', 'crossed', 'speed', 'chapters', 'left')}
        expect(lists == {'subtitles': '1 true 4', 'crossed': '1 true 4', 'speed': '3 true 4', 'chapters': '4 true 4', 'left': '1 true 4'}, f'its lists open beside it, on the side with room {lists}')
        expect(report['beside.chosen'].startswith('0 false') and float(report['chosen.speed']) == 1.5, 'a choice there counts and closes both')
        expect(report['beside.escaped'].startswith('0 true'), 'Escape closes the list first')
        expect(report['corner.open'] == 'true' and number('corner.right') >= 8 and number('corner.below') >= 8, 'it stays inside the window')
        expect(report['pinned'] == 'true' and report['unpinned'] == 'true', 'the window is kept on top and released')
        shots = list((folder / 'data/pictures').glob('film *.png'))
        size = len(shots) == 1 and shots[0].read_bytes()[16:24]
        expect(size == (1280).to_bytes(4, 'big') + (720).to_bytes(4, 'big'), f'a screenshot has the size of the video {[s.name for s in shots]}')
    still, film, none = beginning.result()
    hdr_still, hdr, hdr_curtain = hdr_picture.result()
    apart = picture_difference(still, film)
    check(apart < 3, f'the first picture shows early, just as the player shows it, {apart:.2f} of 255 apart', failures)
    check(none is None and hdr_curtain is None, 'nothing covers the place of the window when that or the picture is unknown', failures)
    check(hdr_still is None and hdr is not None, 'HDR waits for the player to draw the picture', failures)
    # Run alone so other test players don't use up the 180 ms resume budget.
    resume_still, resumed, curtain = first_picture('resumed', slow, f'10.0\t0.0\t{slow}\t20.0\n'.replace('/', '\\'), window=PLACE)
    if resume_still is None:
        check(False, 'no early picture at the saved position', failures)
    else:
        at_resume = picture_difference(resume_still, resumed)
        at_start = picture_difference(resume_still, film)
        check(at_resume < 3 and at_resume < at_start,
              f'the early picture matches the saved position ({at_resume:.2f} apart) better than the beginning ({at_start:.2f})', failures)
        check(curtain is not None, 'it already shows while the window opens', failures)
        if curtain:
            (width, height), (_, room) = (map(int, canvas[0].split()) for canvas in (curtain, resume_still))
            above = round((height - room) * TITLE / (TITLE + BAR))
            middle = [resume_still[0], resume_still[1], curtain[2][above * width * 3:][:room * width * 3]]
            apart = picture_difference(middle, resume_still)
            check(apart < 1, f'just where the window draws it, {apart:.2f} apart', failures)
    parts = parts.result()
    check(parts['colors'] == 'r' * 6 + 'g' * 6 and parts['second'] in ('第 2 章', 'Chapter 2'), f"every chapter has its own picture {parts['colors']}", failures)
    dialog = dialog.result()
    check(int(dialog['frames']) >= 20 and dialog['after.playing'] == 'true', f"the video goes on behind the file dialog, {dialog['frames']} frames in 1.5 s", failures)
    start = start.result()
    check(start['films'] == 'film.mkv 0:20,halves.mkv 0:15', f"the start screen lists what is unfinished and still there {start['films']}", failures)
    kept = int(start['films.kept'])
    for taken, back, how in (('taken.out', 'put.back', 'the button on a film'), ('taken.out.again', 'put.back.again', 'Tab and Enter')):
        check((start[taken], int(start[f'{taken}.kept'])) == ('halves.mkv 0:15', kept - 1), f"{how} takes it out of the list and the history {start[taken]}", failures)
        check((start[back], int(start[f'{back}.kept'])) == (start['films'], kept), f"and it comes back to its place {start[back]}", failures)
    sky, card = pixel(OUTPUT / 'start/start.ppm', .1, .3), pixel(OUTPUT / 'start/start.ppm', *point(start, 'card'))
    check(sky[2] > sky[1] + 40 and card != sky, f'dusk is painted, with a card of glass on it {sky, card}', failures)
    check(start['loaded'] == 'true' and 20 <= float(start['chosen.position']) < 24, f"a press goes on with the film {start['chosen.position']}", failures)
    check(start['forgotten'] == 'true', 'clearing the history empties the list', failures)
    button = [pixel(OUTPUT / f'start/{name}.ppm', *point(start, 'button')) for name in ('start', 'flowing', 'flowed')]
    apart = [max(abs(a - b) for a, b in zip(button[0], other)) for other in button[1:]]
    check(apart[0] > 20 and apart[1] < 4, f'the main button flows once under the pointer and ends as it began {button}', failures)
    high, noticed, alone = (float(start[key]) for key in ('height', 'height.notice', 'height.alone'))
    check(start['gear'] == 'true', 'the gear on the card opens the settings', failures)
    check(start['stays'] == 'true', 'and a click beside them leaves them open', failures)
    check(start['arrows'] == 'true', 'the arrows go through the menu, round from its end, and Enter presses', failures)
    check(alone < 160 < high < noticed - 45, f"the card is as high as what it shows {alone, high, noticed}", failures)
    check_dual(dual.result(), failures)
    check_repeat(repeat.result(), failures)
    check_button(offered.result(), failures)
    check_jump(jump.result(), failures)
    check_quick(quick.result(), usual.result(), failures)
    lone, choice, inside, formats = lone.result(), choice.result(), inside.result(), formats.result()
    check((lone['names'], lone['subtitled']) == ('2_English.srt', 'true'), f"the only subtitles of the only film show {lone['names']}", failures)
    check((choice['names'], choice['subtitled']) == ('2_English.srt, 3_Dansk.srt, 4_Suomi.srt, 5_Norsk.srt, 10_French.srt', 'false'), f"several are listed in order {choice['names']}", failures)
    check(inside['names'] == '日本語, 2_English.srt' and inside['external'] != 'yes', f"and never replace those in the film {inside['names'], inside['external']}", failures)
    played = [formats[f'format.{number}'].split(' ')[0] for number in range(len(FORMATS))]
    moving = all(float(formats[f'position.{number}'] or 0) > 0 for number in range(len(FORMATS)))
    check(played == [name for name, *_ in FORMATS] and moving, f"other formats play one after another {[formats[f'format.{n}'] for n in range(len(FORMATS))]}", failures)
    series = series.result()
    order = [series[key] for key in ('first', 'second', 'third', 'last', 'back')]
    check(order == ['ep 1.mkv false true', 'ep 2.mkv true true', 'ep 10.mkv true false', 'ep 10.mkv true false', 'ep 2.mkv true true'],
          f'the next episode is one press away, and follows by itself {order}', failures)
    check(series['ended'] == 'true', 'the last one stays at its end', failures)
    kept = (OUTPUT / 'series/data/window.txt').read_text().split()
    check(series['maximized'] == 'true' and kept == '60 50 1100 700 1'.split(), f'a maximized window opens maximized and keeps its size {kept}', failures)
    single, seconds = single.result()
    check(single['size'] == '1100x700', f"the window opens as it was left {single['size']}", failures)
    check(single['name'] == 'ep 2.mkv', f"a second video opens in the same window, handed over in {seconds * 1000:.0f} ms", failures)
    names = names.result()
    print(f'      long names: {names}')
    check(names['tip'].split('|')[0] in names['names'].split('|') and (names['early'], names['shown'], names['left']) == ('false', 'true', 'true'), 'a name that is cut shows whole under the pointer, and leaves with the list', failures)
    keyboard = keyboard.result()
    check(keyboard['tip.early'] == 'false' and keyboard['tip'] == 'true false 字幕|' and keyboard['tip.key'] == '全螢幕|F' and keyboard['tip.left'] == 'true',
          f"a button says what it does after a moment, on glass {keyboard['tip'], keyboard['tip.key']}", failures)
    check(keyboard['before'].startswith('false') and keyboard['play'].startswith('true 14 ') and keyboard['released'].startswith('false'), 'the ring shows only for the keyboard', failures)
    check((keyboard['entered'], keyboard['space'], keyboard['pressed']) == ('false', 'true', 'false'), 'Enter presses the button with the ring, and Space still pauses', failures)
    top = lambda key: float(keyboard[key].split()[2])
    check(top('list.last') - top('list.first') == 210, f"the arrows go round inside a list {keyboard['list.last'], keyboard['list.first']}", failures)
    check(float(keyboard['slid']) == 90 and (keyboard['speeds'], keyboard['speed'], keyboard['closed']) == ('3', '1.250000', '0'), 'volume and speed can be set without the pointer', failures)
    check(all(keyboard[key].startswith('true') for key in ('list', 'returned', 'kept', 'settings.ring', 'gear')) and keyboard['subtitles'] == '1 true', 'the ring goes into lists and back, and stays after a choice', failures)
    check((keyboard['settings'], keyboard['resume.before'], keyboard['resume.after']) == ('true', 'true', 'false'), 'so can the settings', failures)
    check((keyboard['fullscreen'], keyboard['rested'], keyboard['woken']) == ('true', 'true', 'true') and keyboard['again'].startswith('true 22 '), 'Tab brings the controls back in full screen', failures)
    check_view(*view.result(), failures)
    check_mini(mini.result(), failures)
    check_news(told.result(), failures)
    check_list(*listed.result(), failures)
    long_list = long_list.result()
    opened, scrolled, dropped = ([int(n) for n in long_list[key].split()] for key in ('opened', 'scrolled', 'dropped'))
    check(opened[0] > 0 and scrolled[0] == 0 and dropped[0] > 0 and opened[1] >= 5 and scrolled[1] == 14, f'a long list opens at the film, scrolls and finds its pictures {opened} {scrolled} {dropped}', failures)
    check(long_list['last'] == '第 1 集　湖畔.mkv', f"a film held at the edge goes on to the end [{long_list['last']}]", failures)
    check_large(large.result(), failures)
    phone = phone.result()['preview'].split()
    ends = [str(color[0] > color[1]).lower() for color in (pixel(OUTPUT / 'phone/film.ppm', .5, y) for y in (.08, .85))]
    width, height = map(int, phone[0].split('x'))
    check(width < height and phone[1:] == ends and ends[0] != ends[1], f'previews of a film from a phone stand upright {phone, ends}', failures)
    wheel = wheel.result()
    level = [round(float(wheel[key])) for key in ('wheel', 'wheel-bar', 'wheel-settings')]
    check(level == [75, 80, 80], f'the wheel turns the volume, but not behind the settings {level}', failures)
    check([wheel[f'awake.{key}'] for key in ('playing', 'paused', 'resumed')] == ['true', 'false', 'true'], 'the screen stays on only while a film plays', failures)
    chosen = chosen.result()
    number = lambda key: float(chosen[key])
    check(number('grip') == 100 and abs(number('grip.dragged') - 80) < 1.5, f"the handle of the volume moves only when it is dragged {chosen['grip'], chosen['grip.dragged']}", failures)
    check(chosen['opened'] == 'true' and chosen['tab'] == '2' and chosen['closed'] == 'true', 'the gear opens the settings and Escape closes them', failures)
    check(chosen['skip'] == '30' and 29 < number('after-skip') - number('before-skip') < 32, 'going forward follows the chosen seconds', failures)
    check(number('brightness') == 2 and 'dynaudnorm' in chosen['night'], 'picture and sound choices reach mpv', failures)
    look = [chosen[key] for key in ('sub-color', 'sub-outline-size', 'sub-font')]
    check(look == ['#FFFFE59A', '3.000000', 'DFKai-SB'], f'subtitles take their look {look}', failures)
    check(number('volume') == 140 and number('lowered') == 100, 'the volume goes beyond 100 only when allowed', failures)
    check(chosen['muted'] == 'yes' and chosen['old-key'] == 'yes', 'a new key works and the old one does not', failures)
    check(number('held') == 2 and number('released') == 1, 'holding the forward key plays faster', failures)
    check(chosen['from-menu'] == 'true', 'the right-click menu opens the settings', failures)
    saved = (OUTPUT / 'settings/data/settings.txt').read_text(encoding='utf-8')
    check('skip=30\n' in saved and 'night=yes\n' in saved and 'key_mute=71\n' in saved, 'choices are saved', failures)
    films = OUTPUT / 'settings/data/films.txt'
    check(not films.exists() or not films.read_text(encoding='utf-8'), 'a cleared history stays empty', failures)
    number = lambda key: float(again[key])
    check(33 < number('resumed.position') < 50, f"a film continues where it stopped {again['resumed.position']}", failures)
    check((number('sub-delay'), number('volume')) == (.2, 60) and abs(number('sub-scale') - 1.1) < .001, 'subtitles and volume are remembered', failures)
    check(number('restarted.position') < 2, 'and starts over when asked', failures)
    # Alone, because these measure the graphics card.
    for name in ('fhd60', 'uhd60'):
        report = play(name, MEDIA / f'{name}.mkv', speed_only=True)
        drops = int(report['drops-after']) - int(report['drops-before'])
        print(f"      {name}: {report['frames']} draws in 4 s, average {float(report['draw-average-ms']):.2f} ms, "
              f"longest {float(report['draw-longest-ms']):.2f} ms, dropped {drops}, "
              f"glass {float(report['glass-ms']):.2f} ms, decoder {report['hwdec']}, {report['renderer']}")
        times = [float(time) for time in report['preview-ms'].split(',')]
        print(f"      {name}: previews after {report['preview-ms']} ms, the first with a new decoder")
        check(max(times) < 1000, f'{name}: previews appear within a second', failures)
        check(0 < float(report['glass-ms']) < 8, f'{name}: the glass is drawn, well within a frame', failures)
        check(drops <= 3, f'{name}: plays without dropping frames', failures)
    if failures:
        sys.exit(f'{len(failures)} checks failed.')
    print('PASS')


if __name__ == '__main__':
    main()
