#!/usr/bin/env bash

export DISPLAY=:0

TARGET="$1"
CUR_ID=$(bspc query -D -d focused)
DEST_ID=$(bspc query -D -d "$TARGET")

[ -z "$DEST_ID" ] || [ "$CUR_ID" = "$DEST_ID" ] && exit 0

mapfile -t DESKTOPS < <(bspc query -D -m focused)
CUR_IDX=-1
DEST_IDX=-1

for i in "${!DESKTOPS[@]}"; do
  [ "${DESKTOPS[$i]}" = "$CUR_ID" ] && CUR_IDX=$i
  [ "${DESKTOPS[$i]}" = "$DEST_ID" ] && DEST_IDX=$i
done

if [ "$DEST_IDX" -lt "$CUR_IDX" ]; then
  DIR="left"
else
  DIR="right"
fi

for wid in $(bspc query -N -d focused -n .window) $(bspc query -N -d "$TARGET" -n .window); do
  xprop -id "$wid" -f _PICOM_SWIPE 8s -set _PICOM_SWIPE "$DIR" 2>/dev/null
done

xprop -root >/dev/null 2>&1
sleep 0.015

bspc desktop -f "$TARGET"
