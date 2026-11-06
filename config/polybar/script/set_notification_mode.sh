#!/usr/bin/env bash
# Dynamic Island monitors notifications; Dunst remains the notification service.
set -eu
config="$HOME/.config/dunst/dunstrc"
case "${1:-}" in
  island) skip=true ;;
  dunst) skip=false ;;
  *) echo "Usage: $0 island|dunst" >&2; exit 2 ;;
esac
python3 - "$config" "$skip" <<'PY'
import pathlib
import re
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()
section = '[dynamic_island_suppress]'
if section not in text:
    text = text.rstrip() + '\n\n' + section + '\n    summary = "*"\n    skip_display = true\n'
pattern = r'(?ms)(^\[dynamic_island_suppress\][^\[]*?^\s*skip_display\s*=\s*)[^\n]*'
text, count = re.subn(pattern, lambda m: m.group(1) + sys.argv[2], text, count=1)
if not count:
    raise SystemExit('Missing skip_display in dynamic_island_suppress')
path.write_text(text)
PY
if pgrep -x dunst >/dev/null 2>&1; then
    dunstctl reload >/dev/null 2>&1 || true
else
    dunst >/dev/null 2>&1 &
fi
