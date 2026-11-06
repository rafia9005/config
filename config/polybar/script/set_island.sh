#!/usr/bin/env bash
# Enable or disable Dynamic Island and reload Polybar with the matching modules.
set -eu
config_dir="$HOME/.config/polybar"
state_file="$config_dir/island-disabled"
pid_file=/tmp/dynamic_island_gtk.pid
case "${1:-}" in
  on)
    rm -f "$state_file"
    bash "$config_dir/script/set_notification_mode.sh" island
    if [ -x "$config_dir/script/dynamic_island_rs/target/release/dynamic-island" ]; then
      "$config_dir/script/dynamic_island_rs/target/release/dynamic-island" >/dev/null 2>&1 &
    else
      python3 -B "$config_dir/script/dynamic_island_gtk.py" >/dev/null 2>&1 &
    fi
    ;;
  off)
    touch "$state_file"
    bash "$config_dir/script/set_notification_mode.sh" dunst
    if [ -r "$pid_file" ]; then
      pid=$(cat "$pid_file")
      if [[ "$pid" =~ ^[0-9]+$ ]] && [ -r "/proc/$pid/cmdline" ] && tr '\0' ' ' < "/proc/$pid/cmdline" | grep -Eq 'dynamic-island|dynamic_island_gtk.py'; then
        kill "$pid" 2>/dev/null || true
      fi
    fi
    ;;
  *) echo "Usage: $0 on|off" >&2; exit 2 ;;
esac
bash "$config_dir/launch.sh" >/dev/null 2>&1 &
