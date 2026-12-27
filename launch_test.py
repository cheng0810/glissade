"""Measure how long Glissade takes to its first frame, alone and with a video, on an isolated desktop.

    python launch_test.py [executable ...]

Give several test builds to compare them. They take turns, so that a busy moment meets them all."""
import os
from pathlib import Path
import shutil
import statistics
import sys

import background_run
import gui_test

RUNS = 15


def launch(executable, video, name):
    folder = gui_test.OUTPUT / 'launch' / name
    result = folder / 'result.txt'
    result.unlink(missing_ok=True)
    env = dict(os.environ, GLISSADE_TEST_LAUNCH=str(result), GLISSADE_DATA=str(folder / 'data'))
    background_run.run([executable, *video], cwd=gui_test.ROOT, env=env, timeout=20)
    times = tuple(map(float, result.read_text().split()))
    # Up to 0.2.0 the first picture was where the film began to play.
    return times if len(times) == 3 else (*times, times[-1])


def main():
    executables = [Path(path).resolve() for path in sys.argv[1:]] or [gui_test.ROOT / 'target/self-test/release/glissade.exe']
    gui_test.make_media()
    film = gui_test.MEDIA / 'fhd60.mkv'
    # Two films to go on with, so that the start screen has everything to show.
    for name in ('alone', 'video'):
        data = gui_test.OUTPUT / 'launch' / name / 'data'
        shutil.rmtree(data, ignore_errors=True)
        data.mkdir(parents=True)
        # The settings may differ between versions, so each run finds the same files.
        lines = [f'20.0\t0.0\t{gui_test.MEDIA / folder / "film.mkv"}\t60.0\n' for folder in ('srt', 'ass')]
        (data / 'films.txt').write_text(''.join(lines), encoding='utf-8')
    times = {executable: ([], [], [], []) for executable in executables}
    for run in range(RUNS + 1):
        for executable in executables:
            alone, *_ = launch(executable, [], 'alone')
            window, picture, plays = launch(executable, [film], 'video')
            # The first run fills the caches.
            if run:
                for kept, time in zip(times[executable], (alone, window, picture, plays)):
                    kept.append(time)
    for executable, kept in times.items():
        print(executable.name)
        for label, values in zip(('start screen', 'window with a video', 'first picture of the video', 'the video plays'), kept):
            values.sort()
            print(f'  {label:27} median {statistics.median(values):6.1f} ms, fastest {values[0]:6.1f}, slowest {values[-1]:6.1f}')


if __name__ == '__main__':
    main()
