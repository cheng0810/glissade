"""Measure the playlist with a folder of 1,000 films, on an isolated desktop.

    python list_test.py [executable ...]

Give several test builds to compare them. They take turns, so that a busy moment meets them all."""
from pathlib import Path
import statistics
import sys

import gui_test

RUNS = 3
SHOWN = (('open', 'opening the list'), ('arrive', 'one picture arrives'), ('scroll', 'scrolling three rows'))


def main():
    executables = [Path(path).resolve() for path in sys.argv[1:]] or [gui_test.ROOT / 'target/self-test/release/glissade.exe']
    gui_test.make_media()
    film = gui_test.make_thousand()
    reports = {executable: [] for executable in executables}
    for run in range(RUNS):
        # Neither is always the first.
        for executable in executables if run % 2 == 0 else executables[::-1]:
            reports[executable].append(gui_test.play('list-large', film, mode='LARGE', executable=executable))
    for executable, runs in reports.items():
        print(executable)
        for key, label in SHOWN:
            for part, meaning in (('call', 'work'), ('seen', 'until it shows')):
                times = [float(time) for report in runs for time in report[f'{key}.{part}'].split(',')]
                print(f'  {label:22} {meaning:15} median {statistics.median(times):7.2f} ms, '
                      f'95% {statistics.quantiles(times, n=20)[-1]:7.2f}, slowest {max(times):7.2f}, {len(times)} times')
        rows = {key: runs[0][key] for key in ('closed.rows', 'view.written', 'arrive.written', 'scroll.written', 'kept', 'total')}
        print(f'  {rows}')


if __name__ == '__main__':
    main()
