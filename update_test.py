"""Update an installed Glissade from a server on this computer, all the way to the opened new version.

Uses the build of `gui-test`, a unique AppId, folders of its own and a background desktop, so an
existing installation is untouched. Requires Python 3.9+ on Windows and Inno Setup.
"""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
from concurrent.futures import ThreadPoolExecutor
import threading
import time
import uuid

from background_run import run
import gui_test
import package_test as package

ROOT = Path(__file__).resolve().parent
OLD, NEW = '0.0.1', '99.0.0'
# Spaces, braces and other scripts must survive the way through the installer.
FILM = '片 名 {x} & more.mkv'


def serve(setup):
    data = setup.read_bytes()
    lists = []

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def send(self, code, body=b'', **headers):
            self.send_response(code)
            for name, value in {'Content-Length': str(len(body)), **headers}.items():
                self.send_header(name, value)
            self.end_headers()
            try:
                # Slow enough to be seen, and stopped.
                for at in range(0, len(body), max(1, len(body) // 25)):
                    self.wfile.write(body[at:at + max(1, len(body) // 25)])
                    if len(body) > 10000:
                        time.sleep(.1)
            except OSError:
                pass

        def do_GET(self):
            if self.path == '/releases/latest':
                self.send(302, Location=f'http://127.0.0.1:{self.server.server_port}/releases/tag/v{NEW}')
            elif self.path == f'/releases/download/v{NEW}/SHA256SUMS.txt':
                lists.append(1)
                digest = '0' * 64 if len(lists) == 1 else hashlib.sha256(data).hexdigest()
                self.send(200, f'{"1" * 64}  Glissade-{NEW}-windows-x64-portable.zip\r\n{digest}  {setup.name}\r\n'.encode())
            elif self.path == f'/releases/download/v{NEW}/{setup.name}':
                self.send(200, data)
            else:
                self.send(404)

    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--iscc', type=Path, default=ROOT.parent / 'glint/.tools/inno/ISCC.exe')
    args = parser.parse_args()
    identity = 'GlissadeTest.' + uuid.uuid4().hex
    scratch = ROOT / 'target/update-test'
    shutil.rmtree(scratch, ignore_errors=True)
    payload, out, data, installed = (scratch / name for name in ('payload', 'report', 'data', 'installed'))
    for folder in (payload / 'mpv', out, data):
        folder.mkdir(parents=True)
    shutil.copy(ROOT / 'target/self-test/release/glissade.exe', payload)
    shutil.copy(ROOT / '.tools/mpv/libmpv-2.dll', payload / 'mpv')
    film = scratch / FILM
    shutil.copy(gui_test.MEDIA / 'plain.mkv', film)
    (data / 'films.txt').write_text(f'20.0\t0.0\t{film}\t60.0\n', encoding='utf-8')
    (data / 'settings.txt').write_text('volume=0\n')

    def build(version):
        subprocess.run([str(args.iscc), '/Q', f'/DPayloadDir={payload}', f'/DOutputDir={scratch}', f'/DAppVersion={version}',
                        f'/DNumericVersion={version}', f'/DAppIdentity={identity}', f'/DRegistryName={identity}',
                        f'/DSettingsFolder={data}', f'/DGroupName={identity}', '/DPacking=zip/1',
                        str(ROOT / 'packaging/windows.iss')], check=True)
        return scratch / f'Glissade-{version}-windows-x64-setup.exe'

    with ThreadPoolExecutor(2) as pool:
        old, new = pool.map(build, (OLD, NEW))
    uninstall = rf'Software\Microsoft\Windows\CurrentVersion\Uninstall\{identity}_is1'
    shortcuts, keys = package.shortcut_state(), package.extension_keys()
    server = serve(new)
    try:
        run([old, '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOICONS', '/TASKS=', f'/DIR={installed}'],
            cwd=scratch, env=dict(os.environ), timeout=60)
        assert package.registry_value(uninstall, 'DisplayVersion') == OLD
        env = dict(os.environ, GLISSADE_DATA=str(data), GLISSADE_TEST_OUTPUT=str(out), GLISSADE_TEST_UPDATE='1',
                   GLISSADE_TEST_RELEASES=f'http://127.0.0.1:{server.server_port}/releases')
        run([installed / 'glissade.exe', film], cwd=scratch, env=env, timeout=60, until=(out / 'again.txt').exists)
        report = dict(line.split('=', 1) for line in (out / 'report.txt').read_text(encoding='utf-8').splitlines())
        print(report)
        assert (out / 'again.txt').exists(), 'The new version did not open'
        # The installer writes its last lines after it opened Glissade.
        time.sleep(1)
        name, position = (out / 'again.txt').read_text(encoding='utf-8').split('|')
        print(f'opened again with {name} at {position}')
        assert name == FILM and float(position) > 19, 'It did not go on with the film'
        assert package.registry_value(uninstall, 'DisplayVersion') == NEW
        states = [report[key][0] for key in ('found', 'failed', 'downloading', 'stopped', 'ready')]
        assert states == ['1', '1', '2', '1', '3'], states
        assert 0 < float(report['part']) < 1
        assert (report['ready.off'], report['ready.on']) == ('0', '3'), 'The switch did not take the update away and bring it back'
        assert (report['late'], report['late.on'], report['again']) == ('1 |', '1', '3'), 'A cancel right after the end was not one'
        assert package.shortcut_state() == shortcuts, 'A real shortcut changed'
    finally:
        server.shutdown()
        try:
            if (installed / 'unins000.exe').exists():
                run([installed / 'unins000.exe', '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'], cwd=scratch, env=dict(os.environ), timeout=60)
        finally:
            leftovers = package.registration_leftovers(identity, uninstall, keys)
            package.remove_test_registration(identity, uninstall, keys)
    assert not leftovers, leftovers
    assert not data.exists(), 'Uninstall left data behind'
    assert not (installed / 'glissade.exe').exists()
    print('PASS: found, refused with a wrong hash, stopped, downloaded, installed and opened again with the film.')


if __name__ == '__main__':
    main()
