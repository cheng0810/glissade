"""Validate both packages and exercise install/update/uninstall on a background desktop.

The installer test uses a unique AppId, registry names, settings folder and no shortcuts, so an
existing installation is untouched, and it verifies that default file associations do not change.
Requires Python 3.9+ on Windows.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import uuid
import winreg
import zipfile

from background_run import run
import gui_test

ROOT = Path(__file__).resolve().parent
FILM = gui_test.MEDIA / 'srt/film.mkv'


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_payload(folder, manifest):
    for item in manifest['files']:
        path = folder / item['path']
        if not path.resolve().is_relative_to(folder.resolve()):
            raise ValueError('Manifest path escapes package')
        if sha256(path) != item['sha256']:
            raise ValueError(f'Payload mismatch: {item["path"]}')


def build_folders_in(data, folders):
    """The folders of the computer that built the package which the file names, in UTF-8 or UTF-16."""
    def named(folder, encoding):
        parts = [re.escape(part.encode(encoding)) for part in re.split(r'[\\/]+', str(folder))]
        wide = rb'\0' if encoding == 'utf-16-le' else b''
        # Either slash, also doubled, and no longer name that only starts the same way.
        separator = rb'(?:[\\/]' + wide + rb'){1,2}'
        return re.search(separator.join(parts) + rb'(?![\w-]' + wide + rb')', data, re.IGNORECASE)
    return [str(folder) for folder in folders
            if any(named(folder, encoding) for encoding in ('utf-8', 'utf-16-le'))]


def clean_env():
    # Ensure the package cannot accidentally borrow DLLs from the dev toolchain.
    env = dict(os.environ, PATH=os.environ['SystemRoot'] + r'\System32;' + os.environ['SystemRoot'])
    return env


def smoke_launch(command, scratch, label):
    """The release has no test hooks. Where the film stopped shows that it was played."""
    film = Path(command[-1]) if len(command) > 1 else None
    data = scratch / f'{label}-data'
    data.mkdir()
    (data / 'settings.txt').write_text('volume=0\n')
    if film:
        (data / 'films.txt').write_text(f'20.0\t0.0\t{film}\t60.0\n', encoding='utf-8')
    run(command, cwd=scratch, env=dict(clean_env(), GLISSADE_DATA=str(data)), timeout=20, close_after=4)
    assert (data / 'window.txt').exists(), 'Glissade did not close by itself'
    if film:
        position = float((data / 'films.txt').read_text(encoding='utf-8').split('\t')[0])
        assert 21 < position < 26, f'The film stopped at {position}'


def registry_exists(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY):
            return True
    except FileNotFoundError:
        return False


def registry_value(key, name=''):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as handle:
            return winreg.QueryValueEx(handle, name)[0]
    except FileNotFoundError:
        return None


def supported_extensions():
    """All that Glissade plays but .ts and .mts, which are TypeScript more often."""
    source = (ROOT / 'src/main.rs').read_text(encoding='utf-8')
    videos = re.search(r'const VIDEOS: [^=]*= \[(.*?)\];', source, re.S)[1]
    return sorted(set(re.findall(r'"([a-z0-9]+)"', videos)) - {'ts', 'mts'})


def default_handlers():
    """Everything that decides which application opens each supported extension."""
    explorer = r'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts'
    state = {}
    for extension in supported_extensions():
        choice = rf'{explorer}\.{extension}\UserChoice'
        state[extension] = (registry_value(rf'Software\Classes\.{extension}'),
                            registry_value(choice, 'ProgId'), registry_value(choice, 'Hash'))
    return state


def check_registration(identity, install_dir, scratch):
    prog_id = f'{identity}.Video'
    capabilities = rf'Software\{identity}\Capabilities'
    assert registry_value(r'Software\RegisteredApplications', identity) == capabilities
    assert registry_value(capabilities, 'ApplicationName') == 'Glissade'
    for extension in supported_extensions():
        assert registry_value(rf'{capabilities}\FileAssociations', f'.{extension}') == prog_id
        assert registry_value(rf'Software\Classes\.{extension}\OpenWithProgids', prog_id) == ''
    # Launch exactly what Explorer would run, with a path that needs quoting.
    command = registry_value(rf'Software\Classes\{prog_id}\shell\open\command')
    film = scratch / 'sample film.mkv'
    shutil.copyfile(FILM, film)
    arguments = [part.strip('"') for part in shlex.split(command, posix=False)]
    assert arguments[0] == str(install_dir / 'glissade.exe') and arguments[1:] == ['%1']
    smoke_launch([arguments[0], str(film)], scratch, 'registered')


def extension_keys():
    """The extension keys that exist already, and so never belong to this run."""
    keys = []
    for extension in supported_extensions():
        keys += [rf'Software\Classes\.{extension}', rf'Software\Classes\.{extension}\OpenWithProgids']
    return {key: registry_exists(key) for key in keys}


def registration_leftovers(identity, uninstall_key, keys_before):
    prog_id = f'{identity}.Video'
    found = [key for key in (rf'Software\Classes\{prog_id}', rf'Software\{identity}', uninstall_key)
             if registry_exists(key)]
    if registry_value(r'Software\RegisteredApplications', identity) is not None:
        found.append('RegisteredApplications')
    for key, existed in keys_before.items():
        if not existed and registry_exists(key):
            found.append(key)
        if key.endswith('OpenWithProgids') and registry_value(key, prog_id) is not None:
            found.append(rf'{key}\{prog_id}')
    return found


def delete_tree(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_ALL_ACCESS) as handle:
            while True:
                try:
                    child = winreg.EnumKey(handle, 0)
                except OSError:
                    break
                delete_tree(rf'{key}\{child}')
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
    except FileNotFoundError:
        pass


def delete_value(key, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as handle:
            winreg.DeleteValue(handle, name)
    except FileNotFoundError:
        pass


def delete_if_empty(key):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
            subkeys, values, _ = winreg.QueryInfoKey(handle)
        if subkeys == 0 and values == 0:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
    except FileNotFoundError:
        pass


def remove_test_registration(identity, uninstall_key, keys_before):
    """Cleans up after a failed install or uninstall, touching only what this run created."""
    assert re.fullmatch('GlissadeTest\\.[0-9a-f]{32}', identity)
    prog_id = f'{identity}.Video'
    delete_tree(rf'Software\Classes\{prog_id}')
    delete_tree(rf'Software\{identity}')
    delete_tree(uninstall_key)
    delete_value(r'Software\RegisteredApplications', identity)
    for key in keys_before:
        if key.endswith('OpenWithProgids'):
            delete_value(key, prog_id)
    # Children precede their parents in this mapping's reverse order.
    for key, existed in reversed(list(keys_before.items())):
        if not existed:
            delete_if_empty(key)


def shortcut_state():
    # Use Windows' resolved shell folders, including redirected Desktop locations.
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r'Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders') as key:
        programs = Path(winreg.QueryValueEx(key, 'Programs')[0])
        desktop = Path(winreg.QueryValueEx(key, 'Desktop')[0])
    paths = [programs / 'Glissade/Glissade.lnk', desktop / 'Glissade.lnk']
    return {str(path): sha256(path) if path.exists() else None for path in paths}


def main():
    if not __debug__:
        raise RuntimeError('Package verification requires Python assertions; do not use -O.')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package_dir', type=Path)
    parser.add_argument('--iscc', type=Path, default=ROOT.parent / 'glint/.tools/inno/ISCC.exe')
    parser.add_argument('--static-only', action='store_true',
                        help='Verify hashes/payload only; do not launch applications or installers')
    args = parser.parse_args()
    package_dir = args.package_dir.resolve()
    identity = 'GlissadeTest.' + uuid.uuid4().hex
    scratch = ROOT / 'target/package-test' / identity.rsplit('.', 1)[1]
    scratch.mkdir(parents=True)
    print(f'Package test evidence: {scratch}', flush=True)
    checked_names = set()
    for line in (package_dir / 'SHA256SUMS.txt').read_text().splitlines():
        digest, name = line.split('  ', 1)
        assert name not in checked_names and re.fullmatch('[0-9a-f]{64}', digest)
        assert Path(name).name == name and sha256(package_dir / name) == digest
        checked_names.add(name)
    archives = list(package_dir.glob('*-portable.zip'))
    assert len(archives) == 1, 'Choose one version directory'
    expected_setup = archives[0].name.removesuffix('-portable.zip') + '-setup.exe'
    assert checked_names == {archives[0].name, expected_setup}, 'Checksum list must cover both packages exactly'
    with zipfile.ZipFile(archives[0]) as archive:
        for item in archive.infolist():
            assert (scratch / item.filename).resolve().is_relative_to(scratch)
        archive.extractall(scratch)
    payload = scratch / archives[0].name.removesuffix('-portable.zip')
    manifest = json.loads((payload / 'package-manifest.json').read_text(encoding='utf-8-sig'))
    version = manifest['version']
    assert archives[0].name == f'Glissade-{version}-windows-x64-portable.zip'
    listed = [item['path'] for item in manifest['files']]
    actual = {p.relative_to(payload).as_posix() for p in payload.rglob('*') if p.is_file()}
    assert len(listed) == len(set(listed)), 'Duplicate payload manifest entry'
    assert 'LICENSE.txt' in listed, 'Packages must carry the project license'
    assert 'THIRD-PARTY-NOTICES.txt' in listed, 'Packages must carry the dependency notices'
    assert actual == set(listed) | {'package-manifest.json'}, 'Manifest does not cover exactly the payload'
    verify_payload(payload, manifest)
    for path in payload.rglob('*'):
        if path.is_file():
            found = build_folders_in(path.read_bytes(), (ROOT, Path.home()))
            assert not found, f'{path.name} names a folder of this computer: {found}'
    assert sha256(payload / 'glissade.exe') == sha256(ROOT / 'target/release/glissade.exe')
    assert sha256(payload / 'mpv/libmpv-2.dll') == sha256(ROOT / '.tools/mpv/libmpv-2.dll')
    if args.static_only:
        result = 'PASS: static package hashes and payload identity only; no launch/install verification.\n'
        (scratch / 'result.txt').write_text(result, encoding='utf-8')
        print(result.strip())
        return
    gui_test.make_media()
    smoke_launch([str(payload / 'glissade.exe')], scratch, 'portable-empty')
    smoke_launch([str(payload / 'glissade.exe'), str(FILM)], scratch, 'portable-film')

    settings = scratch / 'settings'
    settings.mkdir()
    saved = [settings / name for name in ('window.txt', 'settings.txt', 'films.txt')]
    for file in saved:
        file.write_text('must be removed by uninstall')
    installer_dir = scratch / 'installer'
    installer_dir.mkdir()
    subprocess.run([str(args.iscc.resolve()), '/Q', f'/DPayloadDir={payload}',
                    f'/DOutputDir={installer_dir}', f'/DAppVersion={version}',
                    f'/DNumericVersion={version.split("-")[0]}', f'/DAppIdentity={identity}',
                    f'/DRegistryName={identity}', f'/DSettingsFolder={settings}',
                    str(ROOT / 'packaging/windows.iss')], check=True)
    setup = installer_dir / f'Glissade-{version}-windows-x64-setup.exe'
    install_dir = scratch / 'installed'
    registry_key = rf'Software\Microsoft\Windows\CurrentVersion\Uninstall\{identity}_is1'
    assert not registry_exists(registry_key)
    common = ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/NOICONS', '/TASKS=']
    shortcuts_before = shortcut_state()
    handlers_before = default_handlers()
    real_settings = Path(os.environ['LOCALAPPDATA']) / 'Glissade/window.txt'
    had_settings = real_settings.exists()
    keys_before = extension_keys()
    assert len(handlers_before) == 17, 'Update the installer when supported formats change'
    try:
        for iteration in range(2):
            run([str(setup), *common, f'/DIR={install_dir}', f'/LOG={scratch / ("install-"+str(iteration)+".log")}'],
                cwd=scratch, env=dict(os.environ), timeout=60)
            assert shortcut_state() == shortcuts_before, 'Packaging test changed a real application shortcut'
            assert default_handlers() == handlers_before, 'Installer changed a default application'
            assert registry_exists(registry_key)
            verify_payload(install_dir, manifest)
            if iteration == 0:
                smoke_launch([str(install_dir / 'glissade.exe')], scratch, 'installed')
                check_registration(identity, install_dir, scratch)
                (install_dir / 'user-film.txt').write_text('must survive update and uninstall')
        assert (install_dir / 'user-film.txt').read_text() == 'must survive update and uninstall'
        assert all(file.exists() for file in saved), 'Updating removed the saved settings'
    finally:
        uninstaller = install_dir / 'unins000.exe'
        try:
            if uninstaller.exists():
                run([str(uninstaller), '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART',
                     f'/LOG={scratch / "uninstall.log"}'], cwd=scratch, env=dict(os.environ), timeout=60)
        finally:
            # Record what the uninstaller missed before removing it from the real registry.
            leftovers = []
            try:
                leftovers = registration_leftovers(identity, registry_key, keys_before)
            finally:
                remove_test_registration(identity, registry_key, keys_before)
        assert shortcut_state() == shortcuts_before, 'Uninstall changed a real application shortcut'
        assert default_handlers() == handlers_before, 'Uninstall changed a default application'
    assert not leftovers, f'Uninstall left registration behind: {leftovers}'
    assert not (install_dir / 'glissade.exe').exists()
    assert not settings.exists(), 'Uninstall left the saved window placement behind'
    assert real_settings.exists() or not had_settings, 'The test removed the real window placement'
    assert (install_dir / 'user-film.txt').is_file()
    result = 'PASS: package hashes, complete mpv payload, portable/installed launches that play a film, file-type registration and its launch command, unchanged default applications, reinstall, uninstall, user-file and real-shortcut preservation; isolated desktop, unique test AppId.\n'
    (scratch / 'result.txt').write_text(result, encoding='utf-8')
    print(result.strip())


if __name__ == '__main__':
    main()
