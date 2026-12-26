#!/usr/bin/env bash
# Installs Vetrata for the current user, in ~/.local (no sudo needed).
set -euo pipefail
cd "$(dirname "$0")"

if command -v cargo >/dev/null; then
    make bin
elif [[ ! -x target/release/vetrata ]]; then
    echo "cargo is missing and there is no compiled binary. See “Building” in README.md." >&2
    exit 1
fi

prefix="$HOME/.local"
desktop="$prefix/share/applications/io.github.irondead5.Vetrata.desktop"
make --silent install PREFIX="$prefix"

# Absolute path: GNOME does not always have ~/.local/bin in its PATH. Quoted only
# when needed, because xdg-mime does not understand quotes.
exec="$prefix/bin/vetrata"
[[ "$exec" =~ ^[A-Za-z0-9/._-]+$ ]] || exec="\"$exec\""
sed -i "s|^Exec=vetrata|Exec=$exec|" "$desktop"

update-desktop-database "$prefix/share/applications" 2>/dev/null || true
gtk-update-icon-cache -qtf "$prefix/share/icons/hicolor" 2>/dev/null || true
echo "Done: look for “Vetrata” in your apps, or run $prefix/bin/vetrata"
