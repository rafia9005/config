#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC_CONFIG="${HOME}/.config/"
DEST_CONFIG="${SCRIPT_DIR}/config"
DEST_HOME="${SCRIPT_DIR}/home"

echo "→ Backing up config to ${SCRIPT_DIR}"

mkdir -p "${DEST_CONFIG}" "${DEST_HOME}"

# ~/.config directories to sync
DIRS=(alacritty bspwm dunst picom pipewire polybar rofi sxhkd wal)

for d in "${DIRS[@]}"; do
    if [ -d "${SRC_CONFIG}${d}" ]; then
        rsync -aq --delete \
            --exclude='__pycache__' \
            --exclude='*.py[cod]' \
            --exclude='.cache' \
            --exclude='build' \
            --exclude='dist' \
            --exclude='target' \
            --exclude='*.egg-info' \
            --exclude='*.log' \
            --exclude='*.tmp' \
            --exclude='*.bk' \
            --exclude='*.bak' \
            "${SRC_CONFIG}${d}/" "${DEST_CONFIG}/${d}/"
        echo "  ✓ config/${d}"
    else
        echo "  ⚠ ${d} — missing in source"
    fi
done

# Standalone ~/.config files
CONFIG_FILES=(libinput-gestures.conf starship.toml)

for f in "${CONFIG_FILES[@]}"; do
    if [ -f "${SRC_CONFIG}${f}" ]; then
        cp "${SRC_CONFIG}${f}" "${DEST_CONFIG}/${f}"
        echo "  ✓ config/${f}"
    else
        echo "  ⚠ ${f} — missing in ~/.config/"
    fi
done

# Home directory dotfiles
HOME_FILES=(.zshrc .Xresources)

for f in "${HOME_FILES[@]}"; do
    if [ -f "${HOME}/${f}" ]; then
        cp "${HOME}/${f}" "${DEST_HOME}/${f}"
        echo "  ✓ home/${f}"
    else
        echo "  ⚠ ${f} — missing in ~/"
    fi
done

echo "→ Done"
