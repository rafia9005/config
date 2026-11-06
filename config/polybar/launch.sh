#!/usr/bin/env bash

rm -f /tmp/polybar_hidden
killall -q polybar

while pgrep -x polybar >/dev/null; do sleep 1; done

if type "xrandr"; then
  for m in $(xrandr --query | grep " connected" | cut -d" " -f1); do
    MONITOR=$m polybar --reload &
  done
else
  polybar --reload &
fi

if [ -f /tmp/dynamic_island_gtk.pid ]; then
  (sleep 0.3 && kill -HUP "$(cat /tmp/dynamic_island_gtk.pid)" 2>/dev/null) &
fi

echo "Polybar запущен..."
