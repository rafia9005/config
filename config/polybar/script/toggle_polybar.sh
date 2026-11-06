#!/usr/bin/env bash
# Toggle Polybar visibility while keeping Dynamic Island active.

STATE_FILE="/tmp/polybar_hidden"
PID_FILE="/tmp/dynamic_island_gtk.pid"

if ! pgrep -x polybar >/dev/null 2>&1; then
    rm -f "$STATE_FILE"
    bash "$HOME/.config/polybar/launch.sh" &
elif xdotool search --onlyvisible --class polybar >/dev/null 2>&1; then
    touch "$STATE_FILE"
    polybar-msg cmd hide >/dev/null 2>&1
    for m in $(bspc query -M 2>/dev/null); do
        bspc config -m "$m" top_padding 0 2>/dev/null || true
    done
else
    rm -f "$STATE_FILE"
    polybar-msg cmd show >/dev/null 2>&1
fi

if [ -f "$PID_FILE" ]; then
    kill -HUP "$(cat "$PID_FILE")" 2>/dev/null || true
fi
