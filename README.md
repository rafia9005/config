# Dotfiles by Rafia9005

![Dotfiles Thumbnail](assets/preview.png)

Personal Arch Linux + `bspwm` dotfiles styled with a **Tokyo Night** aesthetic, featuring a custom GTK3 + Cairo **Dynamic Island** overlay.

---

## Repository Structure

```text
myconf/
├── config/                     # Target: ~/.config/
│   ├── alacritty/              # Alacritty terminal configuration
│   ├── bspwm/                  # bspwm window manager & helper scripts
│   ├── dunst/                  # Dunst notification daemon
│   ├── picom/                  # Picom compositor (blur, transparency, animations)
│   ├── pipewire/               # PipeWire audio configuration
│   ├── polybar/                # Polybar bar & Dynamic Island GTK script
│   ├── rofi/                   # Rofi launcher & window switcher themes
│   ├── sxhkd/                  # sxhkd hotkey daemon bindings
│   ├── wal/                    # pywal colorschemes & templates
│   ├── libinput-gestures.conf  # Touchpad gesture bindings
│   └── starship.toml           # Starship shell prompt
├── home/                       # Target: ~/
│   ├── .Xresources             # X11 DPI / cursor / font resources
│   └── .zshrc                  # Zsh shell configuration
├── extras/                     # Optional / app-specific configs
│   ├── browser.desktop         # Custom Brave HiDPI desktop entry (~/.local/share/applications/)
│   └── vscode/settings.json    # VS Code user settings
├── install.sh                  # Automated Arch Linux dependency & dotfile installer
├── update.sh                   # Syncs live ~/.config/* & ~/* changes back into this repo
└── README.md
```

---

## Dynamic Island (`config/polybar/script/dynamic_island_gtk.py`)

A Mac/iPhone-style GTK3 + Cairo overlay pinned to the top center of Polybar:

- **Media Player**: MPRIS metadata (`playerctl`), album art, 5-bar `cava` visualizer, synced LRC lyrics (`lrclib.net`), seek bar, and playback controls.
- **Notifications**: D-Bus notification monitor with urgency styling, app icons, and DND (`dunstctl`) awareness.
- **System HUDs**: Instant volume, mic mute, brightness, battery/AC, and Bluetooth connection popups.
- **Clock & Control Center**: Quick toggles for Wi-Fi, Bluetooth, DND, Caffeine (`xset`), plus brightness & volume sliders.
- **Gestures & Flags**: Swipe/scroll or right-click to switch views; `--toggle-clock` and `--toggle-controls` CLI flags for keybindings.

---

## Installation (Arch Linux)

1. Clone this repository:
   ```bash
   git clone https://github.com/rafia9005/config.git ~/repos/myconf
   cd ~/repos/myconf
   ```

2. Run the installer (installs `pacman` + AUR packages, sets up GTK/Qt5 defaults, backs up `~/.config`, and copies dotfiles):
   ```bash
   chmod +x install.sh
   ./install.sh
   ```

3. Restart your session or log in to **bspwm**.

---

## Updating Repository from Live Config

If you edit files in `~/.config/` or `~/`, run `update.sh` from the repo root to sync them back:

```bash
./update.sh
```

---

## Keybindings

| Shortcut | Action |
| :--- | :--- |
| `Super + Return` | Open Terminal (`alacritty`) |
| `Super + M` | Application Launcher (`rofi`) |
| `Super + Q` | Close focused window |
| `Super + E` | File Manager (`thunar`) |
| `Super + Alt + R` | Restart `bspwm` |
| `Super + Shift + B` | Toggle Polybar visibility (keep Dynamic Island) |
| `Super + Alt + S` | Open Rice Studio (GTK3 ricing settings) |
| `Print` | Screenshot |

---

## License

Feel free to use, modify, and share these dotfiles. Contributions are welcome!
