#!/bin/sh
# Installs Glissade for the current user, or removes it: ./install.sh [--remove]
# Takes the files beside it in a package, and the release build in a checkout.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
program=$HOME/.local/lib/glissade
command=$HOME/.local/bin/glissade
entry=$data/applications/glissade.desktop
icons=$data/icons/hicolor/scalable/apps
case ${1:-} in
--remove)
    rm -f "$command" "$entry" "$icons"/glissade.svg "$icons"/glissade-[0-9]*.svg "$program/glissade" "$program/mpv/libmpv.so.2" "$program"/fonts/Inter-*.ttf
    rmdir "$program/mpv" "$program/fonts" "$program" 2> /dev/null || true
    echo 'Glissade was removed. Its settings are still in ~/.config/glissade.'
    ;;
'')
    if [ -e "$here/glissade" ]; then
        build=$here
        fonts=$here/fonts
        picture=$here/glissade.svg
    else
        build=$here/../../target/release
        fonts=$here/../../assets/linux/inter
        picture=$here/../../assets/icons/app.svg
    fi
    for file in "$build/glissade" "$build/mpv/libmpv.so.2" "$fonts/Inter-Regular.ttf" "$picture"; do
        [ -e "$file" ] || { echo "Missing: $file" >&2; exit 1; }
    done
    # A new program of the user would become the default by itself. The choice stays as it was.
    kinds=$(sed -n 's/^MimeType=//p' "$here/glissade.desktop" | tr ';' ' ')
    default() { xdg-mime query default "$1" 2> /dev/null || true; }
    defaults=$(for kind in $kinds; do echo "$kind $(default "$kind")"; done)
    # Replaces files instead of writing into them, so that a Glissade that is running goes on.
    install -Dm755 "$build/glissade" "$program/glissade.new"
    install -Dm755 "$build/mpv/libmpv.so.2" "$program/mpv/libmpv.so.2.new"
    mv "$program/glissade.new" "$program/glissade"
    mv "$program/mpv/libmpv.so.2.new" "$program/mpv/libmpv.so.2"
    for font in "$fonts"/Inter-*.ttf; do
        install -Dm644 "$font" "$program/fonts/${font##*/}"
    done
    mkdir -p "$(dirname "$command")" "$(dirname "$entry")"
    ln -sfn "$program/glissade" "$command"
    # A running desktop goes on showing the old picture of a name, so another picture gets another.
    icon=$icons/glissade-$(cksum < "$picture" | cut -d ' ' -f 1).svg
    rm -f "$icons"/glissade.svg "$icons"/glissade-[0-9]*.svg
    install -Dm644 "$picture" "$icon"
    # Desktops may not look for programs in ~/.local/bin.
    # A running desktop does not look for new icons by their name.
    sed -e "s|^Exec=glissade|Exec=\"$command\"|" -e "s|^Icon=glissade|Icon=$icon|" \
        "$here/glissade.desktop" > "$entry"
    echo 'Glissade was installed. Choose it in the "Open with" menu of a video.'
    ;;
*)
    echo 'Usage: ./install.sh [--remove]' >&2
    exit 2
    ;;
esac
if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$data/applications" || true
fi
if [ -n "${defaults:-}" ]; then
    echo "$defaults" | while read -r kind before; do
        if [ -n "$before" ] && [ "$(default "$kind")" != "$before" ]; then
            xdg-mime default "$before" "$kind"
        fi
    done
fi
