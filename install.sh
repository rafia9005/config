#!/bin/bash

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m'

print_info() {
    echo -e "${BLUE}[INFO]${NC} $1"
}

print_success() {
    echo -e "${GREEN}[SUCCESS]${NC} $1"
}

print_warning() {
    echo -e "${YELLOW}[WARNING]${NC} $1"
}

print_error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

if [ "$EUID" -eq 0 ]; then
    print_error "Don't run this script as root!"
    exit 1
fi

if [ ! -f /etc/arch-release ]; then
    print_error "This script is only for Arch Linux!"
    exit 1
fi

print_info "Starting dependency installation..."
echo ""

print_info "Updating system..."
sudo pacman -Syu --noconfirm

PACKAGES=(
    # Core Xorg & Window Manager
    "xorg"
    "xorg-server"
    "xorg-xinit"
    "xorg-xrandr"
    "xorg-xset"
    "xorg-xsetroot"
    "xorg-xrdb"
    "bspwm"
    "sxhkd"
    "picom"
    "xdg-desktop-portal"
    "xdg-desktop-portal-gtk"

    # Bar, Notifications & Dynamic Island
    "polybar"
    "dunst"
    "libnotify"
    "python"
    "python-gobject"
    "python-cairo"
    "python-dbus"
    "playerctl"
    "cava"
    "rofi"
    "alacritty"

    # Audio (PipeWire)
    "pipewire"
    "pipewire-pulse"
    "pipewire-alsa"
    "wireplumber"
    "pavucontrol"
    "alsa-utils"

    # Bluetooth, Network & Power
    "bluez"
    "bluez-utils"
    "networkmanager"
    "network-manager-applet"
    "brightnessctl"
    "light"
    "acpi"
    "acpid"

    # Shell, File Manager & Utilities
    "zsh"
    "starship"
    "thunar"
    "thunar-volman"
    "thunar-archive-plugin"
    "gvfs"
    "nitrogen"
    "feh"
    "scrot"
    "maim"
    "sxiv"
    "xclip"
    "xsel"
    "xdotool"
    "xdo"
    "xprop"
    "libinput"
    "xf86-input-libinput"
    "htop"
    "neofetch"
    "git"
    "curl"
    "wget"
    "rsync"
    "unzip"
    "zip"
    "p7zip"
    "unrar"

    # Fonts, Themes & Display Manager
    "ttf-dejavu"
    "ttf-liberation"
    "noto-fonts"
    "noto-fonts-emoji"
    "ttf-font-awesome"
    "ttf-jetbrains-mono"
    "ttf-jetbrains-mono-nerd"
    "lightdm"
    "lightdm-gtk-greeter"
    "gtk3"
    "gtk4"
    "gtk-engine-murrine"
    "gtk-engines"
    "gnome-themes-extra"
    "lxappearance"
    "qt5ct"
    "kvantum"
    "papirus-icon-theme"
    "arc-icon-theme"
    "xcursor-themes"
    "breeze"
    "xsettingsd"
    "dconf-editor"
)

print_info "Installing main packages..."
sudo pacman -S --noconfirm --needed "${PACKAGES[@]}"

echo ""
print_success "All main packages successfully installed!"
echo ""

if ! command -v yay &> /dev/null; then
    print_info "Installing yay (AUR helper)..."
    pushd /tmp > /dev/null
    rm -rf /tmp/yay
    git clone https://aur.archlinux.org/yay.git
    cd yay
    makepkg -si --noconfirm
    popd > /dev/null
    print_success "yay successfully installed!"
else
    print_success "yay already installed"
fi

AUR_PACKAGES=(
    "libinput-gestures"
    "python-pywal"
    "picom-git"
    "polybar-git"
    "escrotum-git"
    "nerd-fonts-complete"
    "nordic-theme"
    "catppuccin-gtk-theme-mocha"
    "gruvbox-material-gtk-theme-git"
    "tokyo-night-gtk-theme-git"
    "bibata-cursor-theme"
    "tela-icon-theme"
)

print_info "Do you want to install packages from AUR? (y/n)"
read -r response
if [[ "$response" =~ ^([yY][eE][sS]|[yY])$ ]]; then
    print_info "Installing packages from AUR..."
    yay -S --noconfirm --needed "${AUR_PACKAGES[@]}"
fi

echo ""

print_info "Setting up libinput-gestures..."
sudo gpasswd -a "$USER" input
if [ -f "${SCRIPT_DIR}/config/libinput-gestures.conf" ]; then
    print_info "Copying libinput-gestures configuration..."
    mkdir -p ~/.config
    cp "${SCRIPT_DIR}/config/libinput-gestures.conf" ~/.config/
    print_success "libinput-gestures configuration successfully copied"
fi

print_info "Creating default GTK configuration..."
mkdir -p ~/.config/gtk-3.0
mkdir -p ~/.config/gtk-4.0

cat > ~/.config/gtk-3.0/settings.ini << 'EOF'
[Settings]
gtk-theme-name=Adwaita-dark
gtk-icon-theme-name=Papirus-Dark
gtk-font-name=JetBrains Mono 10
gtk-cursor-theme-name=Breeze_Snow
gtk-cursor-theme-size=24
gtk-toolbar-style=GTK_TOOLBAR_BOTH_HORIZ
gtk-toolbar-icon-size=GTK_ICON_SIZE_LARGE_TOOLBAR
gtk-button-images=1
gtk-menu-images=1
gtk-enable-event-sounds=1
gtk-enable-input-feedback-sounds=0
gtk-xft-antialias=1
gtk-xft-hinting=1
gtk-xft-hintstyle=hintfull
gtk-xft-rgba=rgb
gtk-application-prefer-dark-theme=1
EOF

print_success "GTK 3.0 configuration successfully created"

cat > ~/.config/gtk-4.0/settings.ini << 'EOF'
[Settings]
gtk-theme-name=Adwaita-dark
gtk-icon-theme-name=Papirus-Dark
gtk-font-name=JetBrains Mono 10
gtk-cursor-theme-name=Breeze_Snow
gtk-cursor-theme-size=24
gtk-application-prefer-dark-theme=1
EOF

print_success "GTK 4.0 configuration successfully created"

cat > ~/.gtkrc-2.0 << 'EOF'
gtk-theme-name="Adwaita-dark"
gtk-icon-theme-name="Papirus-Dark"
gtk-font-name="JetBrains Mono 10"
gtk-cursor-theme-name="Breeze_Snow"
gtk-cursor-theme-size=24
gtk-toolbar-style=GTK_TOOLBAR_BOTH_HORIZ
gtk-toolbar-icon-size=GTK_ICON_SIZE_LARGE_TOOLBAR
gtk-button-images=1
gtk-menu-images=1
gtk-enable-event-sounds=1
gtk-enable-input-feedback-sounds=0
gtk-xft-antialias=1
gtk-xft-hinting=1
gtk-xft-hintstyle="hintfull"
gtk-xft-rgba="rgb"
EOF

print_success "GTK 2.0 configuration successfully created"

print_info "Creating Qt5 configuration..."
mkdir -p ~/.config/qt5ct
cat > ~/.config/qt5ct/qt5ct.conf << 'EOF'
[Appearance]
color_scheme_path=/usr/share/qt5ct/colors/darker.conf
custom_palette=false
icon_theme=Papirus-Dark
standard_dialogs=default
style=Breeze

[Fonts]
fixed=@Variant(\0\0\0@\0\0\0\x1e\0J\0\x65\0t\0\x42\0r\0\x61\0i\0n\0s\0 \0M\0o\0n\0o@$\0\0\0\0\0\0\xff\xff\xff\xff\x5\x1\0\x32\x10)
general=@Variant(\0\0\0@\0\0\0\x1e\0J\0\x65\0t\0\x42\0r\0\x61\0i\0n\0s\0 \0M\0o\0n\0o@$\0\0\0\0\0\0\xff\xff\xff\xff\x5\x1\0\x32\x10)

[Interface]
activate_item_on_single_click=1
buttonbox_layout=0
cursor_flash_time=1000
dialog_buttons_have_icons=1
double_click_interval=400
gui_effects=@Invalid()
keyboard_scheme=2
menus_have_icons=true
show_shortcuts_in_context_menus=true
stylesheets=@Invalid()
toolbutton_style=4
underline_shortcut=1
wheel_scroll_lines=3

[SettingsWindow]
geometry=@ByteArray()
EOF

print_success "Qt5 configuration successfully created"

if ! grep -q "QT_QPA_PLATFORMTHEME" ~/.profile 2>/dev/null; then
    echo 'export QT_QPA_PLATFORMTHEME=qt5ct' >> ~/.profile
    print_success "QT_QPA_PLATFORMTHEME added to ~/.profile"
fi

print_success "GTK & Qt configuration setup complete!"
echo ""

print_info "Enabling services..."
sudo systemctl enable NetworkManager
sudo systemctl enable acpid
sudo systemctl enable bluetooth

print_success "Services successfully enabled!"
echo ""

print_info "Do you want to copy all configurations to ~/.config? (y/n)"
read -r response
if [[ "$response" =~ ^([yY][eE][sS]|[yY])$ ]]; then
    print_info "Creating backup of old configuration..."
    if [ -d ~/.config ]; then
        BACKUP_DIR="${HOME}/.config.backup.$(date +%Y%m%d_%H%M%S)"
        mv ~/.config "$BACKUP_DIR"
        print_success "Backup created at $BACKUP_DIR"
    fi

    print_info "Copying configurations..."
    mkdir -p ~/.config

    CONFIG_DIRS=(alacritty bspwm dunst picom pipewire polybar rofi sxhkd wal)
    for dir in "${CONFIG_DIRS[@]}"; do
        if [ -d "${SCRIPT_DIR}/config/${dir}" ]; then
            cp -r "${SCRIPT_DIR}/config/${dir}" ~/.config/
            print_success "Configuration $dir successfully copied"
        fi
    done

    CONFIG_FILES=(libinput-gestures.conf starship.toml)
    for file in "${CONFIG_FILES[@]}"; do
        if [ -f "${SCRIPT_DIR}/config/${file}" ]; then
            cp "${SCRIPT_DIR}/config/${file}" ~/.config/
            print_success "File $file copied to ~/.config/"
        fi
    done

    for home_file in .zshrc .Xresources; do
        if [ -f "${SCRIPT_DIR}/home/${home_file}" ]; then
            cp "${SCRIPT_DIR}/home/${home_file}" ~/
            print_success "File $home_file copied to ~/"
        fi
    done

    if [ -f "${SCRIPT_DIR}/extras/browser.desktop" ]; then
        mkdir -p ~/.local/share/applications
        cp "${SCRIPT_DIR}/extras/browser.desktop" ~/.local/share/applications/
        print_success "File browser.desktop copied to ~/.local/share/applications/"
    fi

    mkdir -p ~/Pictures

    print_success "All configurations successfully copied!"
fi

echo ""

print_info "Setting permissions for scripts..."
for script in \
    ~/.config/bspwm/bspwmrc \
    ~/.config/bspwm/title_bar.sh \
    ~/.config/polybar/launch.sh
do
    if [ -f "$script" ]; then
        chmod +x "$script"
    fi
done

if [ -d ~/.config/bspwm/scripts ]; then
    find ~/.config/bspwm/scripts -type f -exec chmod +x {} +
fi

if [ -d ~/.config/polybar/script ]; then
    find ~/.config/polybar/script -type f \( -name "*.sh" -o -name "*.py" -o -name "brightness" -o -name "wifi" \) -exec chmod +x {} +
fi

if command -v cargo &> /dev/null && [ -d ~/.config/polybar/script/dynamic_island_rs ]; then
    print_info "Building Rust Dynamic Island binary..."
    (cd ~/.config/polybar/script/dynamic_island_rs && cargo build --release) && \
        print_success "Rust Dynamic Island binary built!" || \
        print_warning "Rust build failed, will fall back to dynamic_island_gtk.py"
fi

print_success "Permissions successfully set!"
echo ""

print_success "======================================"
print_success "    INSTALLATION COMPLETE!"
print_success "======================================"
echo ""
print_info "Next steps:"
echo "1. Logout from current session"
echo "2. Login with BSPWM as window manager (or run startx)"
echo ""
print_info "To enable touchpad gestures, run:"
echo "   libinput-gestures-setup start"
echo "   libinput-gestures-setup autostart"
echo ""
print_info "Important shortcuts:"
echo "   Super + Return       : Terminal (Alacritty)"
echo "   Super + M            : Application Launcher (Rofi)"
echo "   Super + Q            : Close Window"
echo "   Super + Alt + R      : Restart BSPWM"
echo "   Super + E            : File Manager (Thunar)"
echo "   Print                : Screenshot"
echo ""
print_warning "Don't forget to restart your system!"
echo ""
