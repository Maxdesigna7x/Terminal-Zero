#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
src=./terminal-zero
if [[ ! -x $src ]]; then
    cargo build --release --locked
    src="${CARGO_TARGET_DIR:-target}/release/terminal-zero"
fi
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/term"
desktop="$data/applications/term.desktop"
icon="$data/icons/hicolor/scalable/apps/term.svg"
mkdir -p "$(dirname "$bin")" "$(dirname "$desktop")" "$(dirname "$icon")"
if [[ -e $bin || -L $bin ]]; then
    if [[ ! -f $bin || -L $bin ]]; then echo "Destino no admitido: $bin" >&2; exit 1; fi
    if ! cmp -s "$src" "$bin"; then
        backups="${XDG_STATE_HOME:-$HOME/.local/state}/terminal-zero"
        mkdir -p "$backups"
        backup=$(mktemp -d "$backups/backup.XXXXXXXX")
        cp -p "$bin" "$backup/term"
        echo "Copia de seguridad en $backup/term"
    fi
fi
tmp=$(mktemp "$bin.XXXXXXXX")
trap 'rm -f -- "$tmp"' EXIT
install -m755 "$src" "$tmp"
mv -fT "$tmp" "$bin"
if [[ ! -e $icon && ! -L $icon ]]; then
    install -m644 term.svg "$icon"
fi
if [[ ! -e $desktop && ! -L $desktop ]]; then
cat > "$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Terminal
GenericName=Terminal minimalista
Comment=Terminal ultrarrápida con pestañas de estado y atajos Ctrl+C / Ctrl+V / Ctrl+Q
Exec="$bin"
Icon=term
Terminal=false
X-TerminalArgExec=-e
X-TerminalArgDir=--working-directory=
Categories=System;TerminalEmulator;
Keywords=terminal;consola;shell;term;
StartupWMClass=term
DESKTOP
else
    echo "Se conserva el lanzador existente $desktop. Comprueba que ejecute $bin."
fi
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$data/applications"
fi
echo "Terminal instalada en $bin"
