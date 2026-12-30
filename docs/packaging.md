# Windows packages

`package.cmd` makes a portable ZIP and an installer from the same executable. Both contain `mpv/libmpv-2.dll`, the license and the notices. The commands here only write local files. They do not publish anything.

## Use a package

| Edition | Start | Update | Remove |
| --- | --- | --- | --- |
| Portable ZIP | Extract the whole archive and run `glissade.exe`. Keep the `mpv` folder beside it | Close Glissade and extract the new ZIP into a new folder | Delete the folder, and `%LOCALAPPDATA%\Glissade` |
| Setup EXE | Run the installer, then open Glissade from the Start menu | Choose **Update** in Glissade, or close it and run the newer installer | Windows Settings → Apps → Glissade → Uninstall |

The installer is for the current user and needs no administrator. Its usual folder is `%LOCALAPPDATA%\Programs\Glissade`. It adds Glissade to **Open with** and Default apps for the videos it plays, and never changes a default. `.ts` and `.mts` are left out, because those files are mostly TypeScript. Uninstalling also deletes the settings and the positions of films.

The packages are unsigned, so Windows may show a warning.

## Build both editions

Set up the [development environment](development.md), then install [Inno Setup 7](https://jrsoftware.org/isdl.php) and run:

```powershell
.\package.cmd
```

If the compiler is not found:

```powershell
.\package.cmd -IsccPath "C:\Tools\Inno Setup 7\ISCC.exe"
```

The version comes from `Cargo.toml`. For 1.1.0 the result is:

```text
dist/1.1.0/
  Glissade-1.1.0-windows-x64-portable.zip
  Glissade-1.1.0-windows-x64-setup.exe
  SHA256SUMS.txt
```

Building the same version again replaces these files. Each package has a `package-manifest.json` with the hash of every file in it.

Packaging fails when `packaging/THIRD-PARTY-NOTICES.txt` is out of date. `python third_party_notices.py` writes it again after dependencies change.

## Check them

The test compares `glissade.exe` with the one in `target/release`, so run it right after packaging:

```powershell
python package_test.py dist\1.1.0 --iscc "C:\Tools\Inno Setup 7\ISCC.exe"
```

It installs, opens, updates and removes the package on an isolated desktop, under a name and in folders of its own, so an installed Glissade stays as it is. It also checks the hashes, that no file names a folder of the computer that built it, that a film plays, and that no default app changes. Without `--iscc` it uses the compiler of a Glint checkout beside this one. `--static-only` checks the files without starting anything.

After `gui-test`, `python update_test.py` updates an installed test copy from a server on this computer.

## The libmpv build

`fetch-mpv.ps1` names the libmpv build and its hash, and `packaging/mpv-READ-ME.txt` and both READMEs tell users which one it is. Change them together.

mpv is only updated with Glissade: the installer carries it, so one update brings both. Look for a newer build before every release, and make a release for it alone when mpv or FFmpeg repairs a security problem. Films come from anywhere, so that matters more here than new functions. After a change run every test, since a new mpv can change how films look or start.

The builds stay on their page for about two months. So the archive is also kept in the release `mpv-<date>` of this repository, where `fetch-mpv.ps1` looks when the first address fails. The hash is the same for both. The release also holds the source code of mpv, FFmpeg and the build scripts at the commits of the build, as the GPL asks of whoever passes the library on.

## Releasing

1. Look for a newer libmpv build, as above.
2. Raise the version, then run `python security_check.py`, the tests, `package.cmd` and `package_test.py`.
3. Push the commit, tag it `v<version>` and push the tag. Never move a tag or replace a published file.
4. Create the release from the tag with the three files of `dist/<version>`, and say in its notes which mpv is inside, with version, date and commit as in `packaging/mpv-READ-ME.txt`, and that the packages are unsigned. For a new libmpv build, create `mpv-<date>` first, with `--latest=false`, so that Glissade does not take it for a new version of itself.

## Updates

Once a day, ten seconds after the start, Glissade asks `github.com` for the latest release. It sends nothing about the user or the films, and **Check for updates** in the settings turns it off.

A new version is announced once, for ten seconds. While a film fills the screen, the window is small or minimized, or another message shows, that waits for a better moment, if need be until a later start. From then on a dot on the settings button, the first entry of the right-click menu and the first row of the settings remain until it is installed. Turning **Check for updates** off takes all of that away and stops a download, and an installer that was already downloaded is not run.

One press downloads the installer, and it is installed when Glissade closes, or at once with **Restart now**. An installer is kept only when its hash is the one in the `SHA256SUMS.txt` of the release. The hash comes from the same place as the installer, so it finds broken downloads, not a release that someone else changed. The portable edition opens the page of the release instead.

A release needs the tag `v<version>` with the files of `dist/<version>`.
