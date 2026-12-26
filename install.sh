#!/bin/sh
# Installs ND75 Configurator for you: the app, its place in the app menu, and the rule that lets it talk to the keyboard.
#
#   curl -fsSL https://raw.githubusercontent.com/xuefeng1331/ND75-Configurator-Linux/main/install.sh | sh
#
# Run it again to update. To take it off again, put "-s -- --remove" at the end.
set -eu

URL=https://github.com/xuefeng1331/ND75-Configurator-Linux/releases/latest/download/nd75-linux-x86_64.tar.gz
BIN=$HOME/.local/bin/nd75
SHARE=${XDG_DATA_HOME:-$HOME/.local/share}
MENU=$SHARE/applications/nd75.desktop
ICONS=$SHARE/icons/hicolor
RULE=/etc/udev/rules.d/70-nd75.rules

stop() { echo "$*" >&2; exit 1; }

as_root() {
    if [ "$(id -u)" = 0 ]; then "$@"
    elif command -v sudo >/dev/null; then sudo "$@"
    elif command -v doas >/dev/null; then doas "$@"
    else return 1; fi
}

remove() {
    rm -f "$BIN" "$MENU" "$ICONS/scalable/apps/nd75.svg" "$ICONS/16x16/apps/nd75.svg"
    if [ -e "$RULE" ]; then
        echo "Taking off the keyboard's rule needs your password."
        as_root rm -f "$RULE" || echo "Still there: $RULE"
    fi
    echo "ND75 Configurator is gone. Your settings, macros and setups are still in ~/.config/nd75."
}

main() {
    [ "$(uname -s)" = Linux ] || stop "This app is only for Linux."
    if [ "${1:-}" = --remove ]; then remove; return; fi
    [ "$(uname -m)" = x86_64 ] || stop "There's no ready-made app for $(uname -m) yet. The README says how to build it."

    # From an unpacked download it takes what's beside it, or else it downloads the newest release.
    from=$(dirname "$0")
    if [ ! -f "$from/nd75" ] || [ ! -f "$from/70-nd75.rules" ]; then
        from=$(mktemp -d)
        trap 'rm -rf "$from"' EXIT
        echo "Downloading..."
        if command -v curl >/dev/null; then curl -fsSL "$URL" -o "$from/nd75.tar.gz"; else wget -qO "$from/nd75.tar.gz" "$URL"; fi || stop "The download didn't work. Is there a connection?"
        tar -xzf "$from/nd75.tar.gz" -C "$from" --strip-components=1
    fi

    mkdir -p "$(dirname "$BIN")" "$(dirname "$MENU")" "$ICONS"
    install -m 755 "$from/nd75" "$BIN"
    cp -r "$from/hicolor/." "$ICONS/"
    touch "$ICONS" # or an old icon cache hides the new one
    # The whole path, because some desktops don't look in ~/.local/bin.
    sed "s|^Exec=.*|Exec=\"$BIN\"|" "$from/nd75.desktop" >"$MENU"

    if ! cmp -s "$from/70-nd75.rules" "$RULE"; then
        echo "Linux keeps apps away from the keyboard's settings. Letting this one in needs your password once."
        if as_root install -m 644 "$from/70-nd75.rules" "$RULE"; then
            as_root udevadm control --reload || true
            as_root udevadm trigger --subsystem-match=hidraw || true
        else
            echo "That didn't work. The app will show you the command for it."
        fi
    fi
    echo "Done. Open \"ND75\" from your app menu, or run: $BIN"
}

main "$@"
