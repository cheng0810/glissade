"""Presses the media keys through Windows while the test build plays a film.

Windows offers media keys only to windows on the desktop in use, so this one shows for some seconds.
Run `build.cmd gui-test` first."""
import os
import shutil
import subprocess
import sys

import gui_test

EXPECTED = ['1 Playing next=True previous=False', 'Pause: 1 Paused', 'Play: 1 Playing', 'TogglePlayPause: 1 Paused',
            'Play: 1 Playing', 'SkipNext: 2 Playing', 'next=False previous=True', 'SkipPrevious: 1 Playing']


def main():
    folder = gui_test.OUTPUT / 'media-keys'
    shutil.rmtree(folder, ignore_errors=True)
    (folder / 'data').mkdir(parents=True)
    # Names of their own, so that no other film gets the keys.
    films = [folder / f'glissade media keys {number}.mkv' for number in (1, 2)]
    for film in films:
        shutil.copy(gui_test.MEDIA / 'halves.mkv', film)
    env = dict(os.environ, GLISSADE_TEST_MEDIA='1', GLISSADE_TEST_OUTPUT=str(folder), GLISSADE_DATA=str(folder / 'data'))
    glissade = subprocess.Popen([gui_test.ROOT / 'target/self-test/release/glissade.exe', films[0]], env=env)
    try:
        keys = subprocess.run(['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', gui_test.ROOT / 'media_keys_test.ps1'],
                              capture_output=True, text=True, errors='replace', timeout=40)
    finally:
        glissade.kill()
        glissade.wait()
    lines = [line.strip() for line in keys.stdout.splitlines() if line.strip()]
    if lines != EXPECTED:
        sys.exit(f'FAIL: {lines}\n{keys.stderr}')
    print('PASS: media keys pause, play and change films.')


if __name__ == '__main__':
    main()
