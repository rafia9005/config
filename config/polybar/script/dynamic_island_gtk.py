#!/usr/bin/env python3
"""Mac/iPhone-style GTK3 + Cairo Dynamic Island overlay for bspwm + Polybar."""

import atexit
import bisect
from collections import OrderedDict
import glob
import hashlib
import json
import math
import os
import pwd
import re
import shlex
import signal
import socket
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request

import cairo
import gi

try:
    import dbus
    from dbus.mainloop.glib import DBusGMainLoop
    DBUS_AVAILABLE = True
except ImportError:
    dbus = None
    DBusGMainLoop = None
    DBUS_AVAILABLE = False

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")

from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango, PangoCairo  # noqa: E402

# ---------------------------------------------------------------------------
# Constants & Tokyo Night Palette
# ---------------------------------------------------------------------------

PID_FILE = "/tmp/dynamic_island_gtk.pid"
POLYBAR_HIDDEN_FILE = "/tmp/polybar_hidden"
POLYBAR_MODE_FILE = "/tmp/polybar_mode"
CAVA_CONF_PATH = "/tmp/polybar-cava-gtk.conf"
ART_CACHE_DIR = "/tmp/island_art_cache"
LYRICS_CACHE_DIR = "/tmp/island_lyrics_cache"
FONT_FAMILY = "JetBrainsMono Nerd Font Propo"

CANVAS_W = 380
CANVAS_H = 132
BAR_H = 18.0

COLLAPSED_W = 230.0
COLLAPSED_H = 18.0
COLLAPSED_R = 8.0

EXPANDED_W = 344.0
EXPANDED_H = 100.0
EXPANDED_LYRICS_H = 116.0
EXPANDED_R = 16.0

HUD_W = 228.0
HUD_H = 28.0
HUD_R = 12.0

CLOCK_COLLAPSED_W = 176.0
CLOCK_COLLAPSED_H = 18.0
CLOCK_COLLAPSED_R = 8.0

CLOCK_EXPANDED_W = 276.0
CLOCK_EXPANDED_H = 74.0
CLOCK_EXPANDED_R = 16.0

CTRL_COLLAPSED_W = 152.0
CTRL_COLLAPSED_H = 18.0
CTRL_COLLAPSED_R = 8.0

CTRL_EXPANDED_W = 324.0
CTRL_EXPANDED_H = 116.0
CTRL_EXPANDED_R = 16.0

USER_COLLAPSED_W = 114.0
USER_COLLAPSED_H = 18.0
USER_COLLAPSED_R = 8.0

USER_EXPANDED_W = 286.0
USER_EXPANDED_H = 78.0
USER_EXPANDED_R = 16.0

AVATAR_PATHS = (
    "~/.config/polybar/avatar.png",
    "~/.config/polybar/avatar.jpg",
    "~/.config/polybar/avatar.jpeg",
    "~/.config/polybar/avatar.webp",
    "~/.face",
    "~/.face.icon",
)

SWIPE_COOLDOWN = 0.28

NOTIF_EXP_W = 344.0
NOTIF_EXP_H = 88.0
NOTIF_EXP_R = 16.0

NOTIF_DND_W = 244.0
NOTIF_DND_H = 18.0
NOTIF_DND_R = 8.0

NOTIFS_COLLAPSED_W = 136.0
NOTIFS_COLLAPSED_H = 18.0
NOTIFS_COLLAPSED_R = 8.0

NOTIFS_EXPANDED_W = 340.0
NOTIFS_EXPANDED_H = 124.0
NOTIFS_EXPANDED_R = 16.0

HUD_DURATION = 2.5
BT_HUD_DURATION = 4.0
USB_HUD_W = 296.0
USB_HUD_H = 54.0
USB_HUD_R = 14.0
USB_HUD_DURATION = 5.5
NOTIF_DURATION = 5.0
NOTIF_CRIT_DURATION = 6.5
NOTIF_DND_DURATION = 2.5
CAVA_BAR_COUNT = 5

BG_COLOR = (0x1A / 255.0, 0x1B / 255.0, 0x26 / 255.0, 1.0)
PILL_BG_HEX = "#24283b"
BORDER_HEX = "#292e42"
FG_HEX = "#c0caf5"
FG_DIM_HEX = "#a9b1d6"
MUTED_HEX = "#565f89"
GREEN_HEX = "#9ece6a"
RED_HEX = "#f7768e"
BLUE_HEX = "#7aa2f7"
MAGENTA_HEX = "#bb9af7"
CYAN_HEX = "#7dcfff"
ORANGE_HEX = "#ff9e64"
YELLOW_HEX = "#e0af68"

SEP = "\x1f"
FORMAT_STR = SEP.join([
    "{{playerName}}",
    "{{status}}",
    "{{xesam:title}}",
    "{{xesam:artist}}",
    "{{xesam:url}}",
    "{{mpris:artUrl}}",
    "{{position}}",
    "{{mpris:length}}",
])


_RGB_CACHE = {}


def hex_to_rgba(hex_str, alpha=1.0):
    """Convert '#rrggbb' to (r, g, b, a) floats in 0..1."""
    rgb = _RGB_CACHE.get(hex_str)
    if rgb is None:
        h = hex_str.lstrip("#")
        rgb = (
            int(h[0:2], 16) / 255.0,
            int(h[2:4], 16) / 255.0,
            int(h[4:6], 16) / 255.0,
        )
        _RGB_CACHE[hex_str] = rgb
    return (rgb[0], rgb[1], rgb[2], alpha)


def format_time(usec):
    """Format microseconds into M:SS or H:MM:SS."""
    sec = max(0, int(usec) // 1_000_000)
    hours, rem = divmod(sec, 3600)
    mins, secs = divmod(rem, 60)
    if hours:
        return f"{hours}:{mins:02d}:{secs:02d}"
    return f"{mins}:{secs:02d}"


def clean_title(player):
    """Clean track title for display."""
    title = player.get("title", "")
    return re.sub(r"\s*-\s*YouTube(\s+Music)?$", "", title, flags=re.IGNORECASE).strip()


def is_dnd_paused():
    """Return True when Dunst notifications are paused (DND mode)."""
    try:
        res = subprocess.run(
            ["dunstctl", "is-paused"],
            capture_output=True,
            text=True,
            timeout=0.5,
        )
        return "true" in res.stdout.lower()
    except Exception:
        return False


def strip_markup(text):
    """Strip HTML/Pango markup tags and collapse whitespace/newlines."""
    if not text:
        return ""
    cleaned = re.sub(r"<[^>]+>", "", str(text))
    cleaned = (
        cleaned.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", '"')
        .replace("&#39;", "'")
    )
    return re.sub(r"\s+", " ", cleaned).strip()


def notif_style(app_name, urgency):
    """Return (icon, accent_hex) matching notification app and urgency."""
    app_l = (app_name or "").lower()
    if urgency == 2:
        return "󰀨", RED_HEX
    if urgency == 0:
        return "󰂚", MUTED_HEX
    if any(k in app_l for k in ("discord", "slack", "telegram", "whatsapp", "element", "signal")):
        return "󰭹", MAGENTA_HEX
    if any(k in app_l for k in ("spotify", "ncspot", "music", "rhythmbox")):
        return "󰓇", GREEN_HEX
    return "󰂚", BLUE_HEX


def detect_source(player):
    """Return (icon, accent_hex) for an MPRIS player."""
    name = player.get("name", "").lower()
    url = player.get("url", "").lower()

    if "spotify" in name or "ncspot" in name:
        return "󰓇", GREEN_HEX
    if "youtube" in url or "youtu.be" in url or "youtube" in name or "pear" in name:
        return "󰗃", RED_HEX
    if "firefox" in name or "zen" in name:
        return "󰈹", ORANGE_HEX
    if any(b in name for b in ("chrom", "brave", "edge", "vivaldi", "opera")):
        return "󰊯", BLUE_HEX
    if "mpv" in name or "vlc" in name:
        return "󰎁", CYAN_HEX
    return "󰎈", MAGENTA_HEX


def pick_active_player(players):
    """Prefer Playing player over Paused; ignore Stopped/empty."""
    playing = [p for p in players if p.get("status") == "Playing" and p.get("title")]
    if playing:
        return playing[0]
    paused = [p for p in players if p.get("status") == "Paused" and p.get("title")]
    if paused:
        return paused[0]
    return None


def get_players_metadata():
    """Return list of dicts for active MPRIS players via playerctl."""
    try:
        res = subprocess.run(
            ["playerctl", "-a", "metadata", "--format", FORMAT_STR],
            capture_output=True,
            text=True,
            timeout=1.5,
        )
    except Exception:
        return []

    if res.returncode != 0 or not res.stdout.strip():
        return []

    players = []
    for line in res.stdout.splitlines():
        parts = line.split(SEP)
        if len(parts) < 8:
            continue
        name, status, title, artist, url, art_url, pos_raw, len_raw = (
            p.strip() for p in parts[:8]
        )
        if not title and status not in ("Playing", "Paused"):
            continue
        players.append({
            "name": name,
            "status": status,
            "title": title,
            "artist": artist,
            "url": url,
            "art_url": art_url,
            "position": int(pos_raw) if pos_raw.isdigit() else 0,
            "length": int(len_raw) if len_raw.isdigit() else 0,
        })
    return players


def get_volume_state():
    """Return (percent, muted) using pactl, or (None, None)."""
    try:
        vol_res = subprocess.run(
            ["pactl", "get-sink-volume", "@DEFAULT_SINK@"],
            capture_output=True,
            text=True,
            timeout=0.8,
        )
        mute_res = subprocess.run(
            ["pactl", "get-sink-mute", "@DEFAULT_SINK@"],
            capture_output=True,
            text=True,
            timeout=0.8,
        )
        if vol_res.returncode != 0:
            return None, None
        m = re.search(r"(\d+)%", vol_res.stdout)
        pct = int(m.group(1)) if m else None
        muted = "yes" in mute_res.stdout.lower() if mute_res.returncode == 0 else False
        return pct, muted
    except Exception:
        return None, None


_BACKLIGHT_CACHE = None


def get_brightness_percent():
    """Return backlight percentage from /sys/class/backlight, or None."""
    global _BACKLIGHT_CACHE
    try:
        if _BACKLIGHT_CACHE is None:
            dirs = glob.glob("/sys/class/backlight/*")
            if not dirs:
                return None
            d = dirs[0]
            with open(os.path.join(d, "max_brightness"), "r") as f:
                mx = int(f.read().strip())
            if mx <= 0:
                return None
            _BACKLIGHT_CACHE = (os.path.join(d, "brightness"), mx)
        b_path, mx = _BACKLIGHT_CACHE
        with open(b_path, "r") as f:
            cur = int(f.read().strip())
        return round(cur * 100 / mx)
    except Exception:
        _BACKLIGHT_CACHE = None
        return None


def get_connected_bt():
    """Return set of connected Bluetooth device names."""
    try:
        res = subprocess.run(
            ["bluetoothctl", "devices", "Connected"],
            capture_output=True,
            text=True,
            timeout=1.0,
        )
        if res.returncode != 0:
            return set()
        devices = set()
        for line in res.stdout.splitlines():
            parts = line.split(" ", 2)
            if len(parts) == 3 and parts[0] == "Device":
                devices.add(parts[2].strip())
        return devices
    except Exception:
        return set()


def get_mic_muted():
    """Return True if default PulseAudio/PipeWire source is muted, False if active, None on error."""
    try:
        res = subprocess.run(
            ["pactl", "get-source-mute", "@DEFAULT_SOURCE@"],
            capture_output=True,
            text=True,
            timeout=0.8,
        )
        if res.returncode != 0:
            return None
        return "yes" in res.stdout.lower()
    except Exception:
        return None


def get_sink_port():
    """Return active port name of default sink (e.g. 'analog-output-headphones'), or None."""
    try:
        def_res = subprocess.run(
            ["pactl", "get-default-sink"],
            capture_output=True,
            text=True,
            timeout=0.8,
        )
        def_sink = def_res.stdout.strip()
        res = subprocess.run(
            ["pactl", "list", "sinks"],
            capture_output=True,
            text=True,
            timeout=0.8,
        )
        if res.returncode != 0:
            return None
        in_target = not def_sink
        for line in res.stdout.splitlines():
            s = line.strip()
            if s.startswith("Name:"):
                in_target = (s.split(":", 1)[1].strip() == def_sink)
            elif in_target and s.startswith("Active Port:"):
                return s.split(":", 1)[1].strip().lower()
    except Exception:
        return None
    return None


_POWER_SUPPLY_CACHE = None


def _discover_power_supply_paths():
    ac_path = None
    bat_cap_path = None
    bat_status_path = None
    for path in sorted(glob.glob("/sys/class/power_supply/*")):
        try:
            with open(os.path.join(path, "type"), "r") as f:
                ptype = f.read().strip()
        except OSError:
            continue
        if ptype == "Mains" and ac_path is None:
            cand = os.path.join(path, "online")
            if os.path.exists(cand):
                ac_path = cand
        elif ptype == "Battery" and bat_cap_path is None:
            cap_cand = os.path.join(path, "capacity")
            if os.path.exists(cap_cand):
                bat_cap_path = cap_cand
                st_cand = os.path.join(path, "status")
                bat_status_path = st_cand if os.path.exists(st_cand) else None
    return ac_path, bat_cap_path, bat_status_path


def get_battery_info():
    """Return (ac_online, capacity, status) from /sys/class/power_supply/*."""
    global _POWER_SUPPLY_CACHE
    ac_online = None
    capacity = None
    status = ""
    try:
        if _POWER_SUPPLY_CACHE is None:
            _POWER_SUPPLY_CACHE = _discover_power_supply_paths()
        ac_path, bat_cap_path, bat_status_path = _POWER_SUPPLY_CACHE
        if ac_path:
            with open(ac_path, "r") as f:
                ac_online = int(f.read().strip())
        if bat_cap_path:
            with open(bat_cap_path, "r") as f:
                capacity = int(f.read().strip())
        if bat_status_path:
            with open(bat_status_path, "r") as f:
                status = f.read().strip()
    except Exception:
        _POWER_SUPPLY_CACHE = None
    return ac_online, capacity, status


def clean_lyric_query(title, artist):
    """Strip common noise suffixes from title and artist before lyrics lookup."""
    t = re.sub(r"\s*-\s*YouTube(\s+Music)?$", "", title or "", flags=re.IGNORECASE)
    t = re.sub(
        r"\s*[\(\[]\s*(official(\s+(music\s+)?(video|audio|lyric\s*video|visualizer))?|lyrics?|audio|hd|4k|mv|feat\.?[^\)\]]*|ft\.?[^\)\]]*)[\)\]]",
        "",
        t,
        flags=re.IGNORECASE,
    )
    t = re.sub(r"\s+", " ", t).strip()
    a = re.sub(r"\s*-\s*Topic$", "", artist or "", flags=re.IGNORECASE).strip()
    return t, a


_LRC_TS_RE = re.compile(r"\[(\d+):(\d+(?:\.\d+)?)\]")


def parse_lrc(lrc_text):
    """Parse LRC synced lyrics into a sorted list of (seconds, text) tuples."""
    if not lrc_text:
        return []
    entries = []
    for raw_line in lrc_text.splitlines():
        matches = list(_LRC_TS_RE.finditer(raw_line))
        if not matches:
            continue
        text = _LRC_TS_RE.sub("", raw_line).strip()
        for m in matches:
            mins = int(m.group(1))
            secs = float(m.group(2))
            entries.append((mins * 60.0 + secs, text))
    entries.sort(key=lambda item: item[0])
    return entries


def fetch_synced_lyrics(title, artist, duration_sec=0.0):
    """Fetch synced LRC lyrics from lrclib.net with /tmp file cache."""
    clean_t, clean_a = clean_lyric_query(title, artist)
    if not clean_t:
        return []

    os.makedirs(LYRICS_CACHE_DIR, exist_ok=True)
    key = hashlib.sha1(f"{clean_t.lower()}|{clean_a.lower()}".encode("utf-8")).hexdigest()
    cache_path = os.path.join(LYRICS_CACHE_DIR, f"{key}.lrc")

    if os.path.exists(cache_path):
        try:
            with open(cache_path, "r", encoding="utf-8") as f:
                cached = f.read()
            return [] if cached == "__NONE__" else parse_lrc(cached)
        except OSError:
            pass

    headers = {"User-Agent": "DynamicIsland/1.0 (https://github.com)"}
    lrc_raw = None
    clean_response = False

    # 1. Try exact /api/get
    try:
        params = {"track_name": clean_t}
        if clean_a:
            params["artist_name"] = clean_a
        if duration_sec and duration_sec > 0:
            params["duration"] = str(int(round(duration_sec)))
        url = "https://lrclib.net/api/get?" + urllib.parse.urlencode(params)
        req = urllib.request.Request(url, headers=headers)
        with urllib.request.urlopen(req, timeout=3.0) as resp:
            data = json.loads(resp.read().decode("utf-8", errors="ignore"))
            clean_response = True
            if isinstance(data, dict) and data.get("syncedLyrics"):
                lrc_raw = data["syncedLyrics"]
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            clean_response = True
    except Exception:
        return []

    # 2. Fallback to /api/search if /api/get had no syncedLyrics
    if not lrc_raw:
        try:
            q = f"{clean_t} {clean_a}".strip()
            url = "https://lrclib.net/api/search?" + urllib.parse.urlencode({"q": q})
            req = urllib.request.Request(url, headers=headers)
            with urllib.request.urlopen(req, timeout=3.0) as resp:
                results = json.loads(resp.read().decode("utf-8", errors="ignore"))
                clean_response = True
                if isinstance(results, list):
                    candidates = [r for r in results if isinstance(r, dict) and r.get("syncedLyrics")]
                    if candidates:
                        if duration_sec and duration_sec > 0:
                            candidates.sort(
                                key=lambda r: abs((r.get("duration") or duration_sec) - duration_sec)
                            )
                        lrc_raw = candidates[0]["syncedLyrics"]
        except urllib.error.HTTPError as exc:
            if exc.code == 404:
                clean_response = True
        except Exception:
            if not clean_response:
                return []

    if lrc_raw:
        try:
            with open(cache_path, "w", encoding="utf-8") as f:
                f.write(lrc_raw)
        except OSError:
            pass
        return parse_lrc(lrc_raw)

    if clean_response:
        try:
            with open(cache_path, "w", encoding="utf-8") as f:
                f.write("__NONE__")
        except OSError:
            pass
    return []


def get_current_lyric(lrc_lines, pos_sec, timestamps=None):
    """Return active lyric line for pos_sec (with 250ms lookahead), or ''."""
    if not lrc_lines:
        return ""
    target = pos_sec + 0.25
    ts = timestamps if timestamps is not None else [item[0] for item in lrc_lines]
    idx = bisect.bisect_right(ts, target) - 1
    if idx < 0:
        return ""
    return lrc_lines[idx][1]


def ensure_cava_config():
    """Write mono 5-bar raw ASCII config for Cava."""
    conf = (
        "[general]\n"
        f"bars = {CAVA_BAR_COUNT}\n"
        "framerate = 20\n"
        "autosens = 1\n\n"
        "[output]\n"
        "channels = mono\n"
        "method = raw\n"
        "raw_target = /dev/stdout\n"
        "data_format = ascii\n"
        "ascii_max_range = 100\n"
        "bar_delimiter = 59\n"
    )
    with open(CAVA_CONF_PATH, "w") as f:
        f.write(conf)


# ---------------------------------------------------------------------------
# Cairo Drawing Helpers
# ---------------------------------------------------------------------------

def current_ear(h, r):
    """Compute concave top-fillet radius where the island meets Polybar's bottom edge."""
    if h <= BAR_H + 1.0:
        return 0.0
    return max(0.0, min(12.0, (h - BAR_H) * 0.45, h - BAR_H - r))


def notch_path(cr, x, y, w, h, r, ear=0.0):
    """Draw a top-flush Dynamic Island notch with optional concave fillets at y = BAR_H."""
    r = max(0.0, min(r, w / 2.0, h))
    ear = max(0.0, min(ear, max(0.0, h - BAR_H - r)))
    cr.new_path()
    if ear > 0.5 and h > BAR_H + ear + r:
        cr.move_to(x - ear, y)
        cr.line_to(x + w + ear, y)
        cr.line_to(x + w + ear, y + BAR_H)
        cr.arc_negative(x + w + ear, y + BAR_H + ear, ear, -math.pi / 2.0, -math.pi)
        cr.line_to(x + w, y + h - r)
        cr.arc(x + w - r, y + h - r, r, 0.0, math.pi / 2.0)
        cr.line_to(x + r, y + h)
        cr.arc(x + r, y + h - r, r, math.pi / 2.0, math.pi)
        cr.line_to(x, y + BAR_H + ear)
        cr.arc_negative(x - ear, y + BAR_H + ear, ear, 0.0, -math.pi / 2.0)
        cr.line_to(x - ear, y)
    else:
        cr.move_to(x, y)
        cr.line_to(x + w, y)
        cr.line_to(x + w, y + h - r)
        cr.arc(x + w - r, y + h - r, r, 0.0, math.pi / 2.0)
        cr.line_to(x + r, y + h)
        cr.arc(x + r, y + h - r, r, math.pi / 2.0, math.pi)
        cr.line_to(x, y)
    cr.close_path()


def notch_path_bottom(cr, x, y, w, h, r, ear=0.0):
    """Draw a bottom-flush Dynamic Island notch with optional concave fillets at y + h - BAR_H."""
    r = max(0.0, min(r, w / 2.0, h))
    ear = max(0.0, min(ear, max(0.0, h - BAR_H - r)))
    by = y + h
    cr.new_path()
    if ear > 0.5 and h > BAR_H + ear + r:
        cr.move_to(x - ear, by)
        cr.line_to(x + w + ear, by)
        cr.line_to(x + w + ear, by - BAR_H)
        cr.arc(x + w + ear, by - BAR_H - ear, ear, math.pi / 2.0, math.pi)
        cr.line_to(x + w, y + r)
        cr.arc_negative(x + w - r, y + r, r, 0.0, -math.pi / 2.0)
        cr.line_to(x + r, y)
        cr.arc_negative(x + r, y + r, r, -math.pi / 2.0, -math.pi)
        cr.line_to(x, by - BAR_H - ear)
        cr.arc(x - ear, by - BAR_H - ear, ear, 0.0, math.pi / 2.0)
        cr.line_to(x - ear, by)
    else:
        cr.move_to(x, by)
        cr.line_to(x + w, by)
        cr.line_to(x + w, y + r)
        cr.arc_negative(x + w - r, y + r, r, 0.0, -math.pi / 2.0)
        cr.line_to(x + r, y)
        cr.arc_negative(x + r, y + r, r, -math.pi / 2.0, -math.pi)
        cr.line_to(x, by)
    cr.close_path()


def rounded_rect_path(cr, x, y, w, h, r):
    """Draw a standard all-corners rounded rectangle path."""
    r = max(0.0, min(r, w / 2.0, h / 2.0))
    cr.new_path()
    cr.arc(x + w - r, y + r, r, -math.pi / 2.0, 0.0)
    cr.arc(x + w - r, y + h - r, r, 0.0, math.pi / 2.0)
    cr.arc(x + r, y + h - r, r, math.pi / 2.0, math.pi)
    cr.arc(x + r, y + r, r, math.pi, 3.0 * math.pi / 2.0)
    cr.close_path()


_FONT_DESC_CACHE = {}
_LAYOUT_CACHE = OrderedDict()
_LAYOUT_CACHE_MAX = 96


def _get_font_desc(size_pt, bold=False):
    key = (size_pt, bold)
    desc = _FONT_DESC_CACHE.get(key)
    if desc is None:
        weight = "Bold " if bold else ""
        desc = Pango.FontDescription.from_string(f"{FONT_FAMILY} {weight}{size_pt}")
        _FONT_DESC_CACHE[key] = desc
    return desc


def _make_layout(cr, text, size_pt, max_w=None, bold=False, align_center=False, single_line=True):
    max_w_key = int(max_w) if (max_w is not None and max_w > 0) else None
    key = (text, size_pt, max_w_key, bold, align_center, single_line)
    cached = _LAYOUT_CACHE.get(key)
    if cached is not None:
        _LAYOUT_CACHE.move_to_end(key)
        layout, _, _ = cached
        PangoCairo.update_layout(cr, layout)
        return layout

    layout = PangoCairo.create_layout(cr)
    layout.set_font_description(_get_font_desc(size_pt, bold))
    if single_line:
        layout.set_single_paragraph_mode(True)
    if max_w_key is not None:
        layout.set_width(int(max_w * Pango.SCALE))
        layout.set_ellipsize(Pango.EllipsizeMode.END)
    if align_center:
        layout.set_alignment(Pango.Alignment.CENTER)
    layout.set_text(text, -1)
    if single_line:
        ink, logical = layout.get_pixel_extents()
        if len(_LAYOUT_CACHE) >= _LAYOUT_CACHE_MAX:
            _LAYOUT_CACHE.popitem(last=False)
        _LAYOUT_CACHE[key] = (layout, ink, logical)
    return layout


def _get_layout_and_extents(cr, text, size_pt, max_w=None, bold=False, align_center=False):
    max_w_key = int(max_w) if (max_w is not None and max_w > 0) else None
    key = (text, size_pt, max_w_key, bold, align_center, True)
    cached = _LAYOUT_CACHE.get(key)
    if cached is not None:
        _LAYOUT_CACHE.move_to_end(key)
        layout, ink, logical = cached
        PangoCairo.update_layout(cr, layout)
        return layout, ink, logical
    if cached is not None:
        layout, ink, logical = cached
        PangoCairo.update_layout(cr, layout)
        return layout, ink, logical
    layout = _make_layout(cr, text, size_pt, max_w=max_w, bold=bold, align_center=align_center, single_line=True)
    return _LAYOUT_CACHE[key]


def measure_text(cr, text, size_pt, max_w=None, bold=False):
    """Return logical (w, h) of rendered PangoCairo text."""
    _, _, logical = _get_layout_and_extents(cr, text, size_pt, max_w=max_w, bold=bold)
    return logical.width, logical.height


def draw_text(
    cr,
    text,
    x,
    y,
    size_pt,
    color_rgba,
    max_w=None,
    bold=False,
    align_center=False,
    vcenter=False,
    ink_vcenter=False,
):
    """Render crisp PangoCairo text at (x, y) (or vertically centered if vcenter/ink_vcenter)."""
    layout, ink, logical = _get_layout_and_extents(
        cr, text, size_pt, max_w=max_w, bold=bold, align_center=align_center
    )
    if ink_vcenter and ink.height > 0:
        draw_y = y - (ink.y + ink.height / 2.0)
    elif vcenter:
        draw_y = y - logical.height / 2.0
    else:
        draw_y = y
    cr.save()
    cr.set_source_rgba(*color_rgba)
    cr.move_to(x, draw_y)
    PangoCairo.show_layout(cr, layout)
    cr.restore()
    return logical.width, logical.height


def draw_centered_glyph(cr, text, cx, cy, size_pt, color_rgba):
    """Render a glyph optically centered at (cx, cy) using its actual ink bounding box."""
    layout, ink, _ = _get_layout_and_extents(cr, text, size_pt)
    draw_x = cx - (ink.x + ink.width / 2.0)
    draw_y = cy - (ink.y + ink.height / 2.0)
    cr.save()
    cr.set_source_rgba(*color_rgba)
    cr.move_to(draw_x, draw_y)
    PangoCairo.show_layout(cr, layout)
    cr.restore()


def _draw_media_icon(cr, kind, cx, cy, size, color_rgba):
    """Draw mathematically centered vector media control icons ('play', 'pause', 'prev', 'next')."""
    cr.save()
    cr.set_source_rgba(*color_rgba)
    if kind == "play":
        h = size * 0.95
        w = size * 0.85
        left = cx - w * 0.40
        cr.new_path()
        cr.move_to(left, cy - h / 2.0)
        cr.line_to(left + w, cy)
        cr.line_to(left, cy + h / 2.0)
        cr.close_path()
        cr.fill()
    elif kind == "pause":
        bar_w = max(2.2, size * 0.24)
        bar_h = size * 0.92
        gap = max(2.2, size * 0.24)
        rounded_rect_path(cr, cx - gap / 2.0 - bar_w, cy - bar_h / 2.0, bar_w, bar_h, bar_w / 2.0)
        cr.fill()
        rounded_rect_path(cr, cx + gap / 2.0, cy - bar_h / 2.0, bar_w, bar_h, bar_w / 2.0)
        cr.fill()
    elif kind == "prev":
        bar_w = max(1.8, size * 0.18)
        h = size * 0.85
        tri_w = size * 0.56
        total_w = bar_w + 1.5 + tri_w
        left = cx - total_w / 2.0
        rounded_rect_path(cr, left, cy - h / 2.0, bar_w, h, bar_w / 2.0)
        cr.fill()
        tri_right = left + total_w
        tri_left = tri_right - tri_w
        cr.new_path()
        cr.move_to(tri_left, cy)
        cr.line_to(tri_right, cy - h / 2.0)
        cr.line_to(tri_right, cy + h / 2.0)
        cr.close_path()
        cr.fill()
    elif kind == "next":
        bar_w = max(1.8, size * 0.18)
        h = size * 0.85
        tri_w = size * 0.56
        total_w = tri_w + 1.5 + bar_w
        left = cx - total_w / 2.0
        cr.new_path()
        cr.move_to(left, cy - h / 2.0)
        cr.line_to(left + tri_w, cy)
        cr.line_to(left, cy + h / 2.0)
        cr.close_path()
        cr.fill()
        rounded_rect_path(cr, left + tri_w + 1.5, cy - h / 2.0, bar_w, h, bar_w / 2.0)
        cr.fill()
    cr.restore()


# ---------------------------------------------------------------------------
# Single-Instance PID Management
# ---------------------------------------------------------------------------

def acquire_single_instance():
    """Terminate any previous dynamic_island_gtk.py instance and record PID."""
    my_pid = os.getpid()
    if os.path.exists(PID_FILE):
        try:
            with open(PID_FILE, "r") as f:
                old_pid = int(f.read().strip())
            if old_pid != my_pid:
                cmdline_path = f"/proc/{old_pid}/cmdline"
                if os.path.exists(cmdline_path):
                    with open(cmdline_path, "rb") as cf:
                        cmdline = cf.read().decode("utf-8", errors="ignore")
                    if "dynamic_island_gtk.py" in cmdline:
                        os.kill(old_pid, signal.SIGTERM)
                        for _ in range(15):
                            if not os.path.exists(f"/proc/{old_pid}"):
                                break
                            time.sleep(0.05)
        except Exception:
            pass

    try:
        with open(PID_FILE, "w") as f:
            f.write(str(my_pid))
    except OSError:
        pass

    def cleanup_pid():
        try:
            if os.path.exists(PID_FILE):
                with open(PID_FILE, "r") as f:
                    if f.read().strip() == str(my_pid):
                        os.remove(PID_FILE)
        except OSError:
            pass

    atexit.register(cleanup_pid)


# ---------------------------------------------------------------------------
# Main GTK3 Dynamic Island Window
# ---------------------------------------------------------------------------

class DynamicIslandWindow(Gtk.Window):
    def __init__(self):
        super().__init__(type=Gtk.WindowType.POPUP)
        self.set_title("DynamicIsland")
        self.set_app_paintable(True)
        self.set_decorated(False)
        self.set_resizable(False)
        self.set_keep_above(True)
        self.stick()
        self.set_default_size(CANVAS_W, CANVAS_H)

        screen = self.get_screen()
        visual = screen.get_rgba_visual()
        if visual is not None:
            self.set_visual(visual)

        self.drawing_area = Gtk.DrawingArea()
        self.drawing_area.set_size_request(CANVAS_W, CANVAS_H)
        self.drawing_area.add_events(
            Gdk.EventMask.ENTER_NOTIFY_MASK
            | Gdk.EventMask.LEAVE_NOTIFY_MASK
            | Gdk.EventMask.POINTER_MOTION_MASK
            | Gdk.EventMask.BUTTON_PRESS_MASK
            | Gdk.EventMask.BUTTON_RELEASE_MASK
            | Gdk.EventMask.SCROLL_MASK
        )
        self.drawing_area.connect("draw", self.on_draw)
        self.drawing_area.connect("enter-notify-event", self.on_enter)
        self.drawing_area.connect("leave-notify-event", self.on_leave)
        self.drawing_area.connect("motion-notify-event", self.on_motion)
        self.drawing_area.connect("button-press-event", self.on_button_press)
        self.drawing_area.connect("button-release-event", self.on_button_release)
        self.drawing_area.connect("scroll-event", self.on_scroll)
        self.add(self.drawing_area)

        # Runtime state
        self.players = []
        self.active_player = None
        self.fullscreen = False
        self.hovered = False
        self.hover_btn = None
        self.leave_timer_id = None
        self.anim_timer_id = None

        # Page & swipe/drag state ('media' or 'clock')
        self.page = "media"
        self.clock_pinned = False
        self.clock_timer_id = None
        self.last_swipe_time = 0.0
        self.drag_active = False
        self.drag_start_x = 0.0
        self.drag_start_y = 0.0
        self.drag_triggered = False
        self.drag_ignore = False

        # Geometry animation state
        self.cur_w = COLLAPSED_W
        self.cur_h = COLLAPSED_H
        self.cur_r = COLLAPSED_R
        self.tgt_w = COLLAPSED_W
        self.tgt_h = COLLAPSED_H
        self.tgt_r = COLLAPSED_R
        self.expand_t = 0.0
        self.tgt_expand = 0.0
        self.island_alpha = 1.0
        self.tgt_alpha = 1.0
        self.closing = False

        # HUD state
        self.hud = None
        self.hud_until = 0.0
        self.hud_timer_id = None

        # USB Drive HUD state
        self.usb_hud = None
        self.usb_until = 0.0
        self.usb_timer_id = None
        self.usb_hovered = False
        self.usb_hits = {}

        # Notification state
        self.notif = None
        self.notif_until = 0.0
        self.notif_duration = NOTIF_DURATION
        self.notif_timer_id = None
        self.notif_hovered = False
        self.notif_history = []
        self.hit_notifs_clear = None
        self._mon_bus = None

        # Cava visualizer state
        self.cava_want = False
        self.cava_targets = [0.12] * CAVA_BAR_COUNT
        self.cava_bars = [0.12] * CAVA_BAR_COUNT
        self._cava_event = threading.Event()
        self._cava_lock = threading.Lock()
        self._pending_cava_values = None
        self._cava_idle_pending = False

        # Animation & redraw caches
        self.polybar_hidden = os.path.exists(POLYBAR_HIDDEN_FILE)
        self.polybar_mode = self._read_polybar_mode()
        self._last_input_state = None
        self._last_anim_time = 0.0
        self._anim_interval_ms = 16
        self._last_clock_str = ""

        # Album art cache
        self.art_url_loaded = ""
        self.art_pixbuf = None
        self.art_loading_url = ""

        # Synced lyrics state
        self.lyrics_key = ""
        self.lyrics_loading_key = ""
        self.lyrics_lines = []
        self.lyrics_timestamps = []
        self.pos_sync_time = time.time()
        self.lyric_timer_id = None

        # Control Center state
        self.caffeine_on = False
        self.ctrl_state = {
            "wifi_on": True,
            "wifi_ssid": "",
            "bt_on": False,
            "dnd_on": False,
            "caffeine_on": False,
            "vol": 50,
            "vol_muted": False,
            "bright": 50,
        }
        self.ctrl_hits = {}

        # User profile & avatar cache
        pw_entry = pwd.getpwuid(os.getuid())
        self.user_name = os.getenv("USER") or pw_entry.pw_name
        gecos = pw_entry.pw_gecos.split(",")[0].strip() if pw_entry.pw_gecos else ""
        self.user_display = gecos or self.user_name
        self.user_host = socket.gethostname()
        self.user_avatar_path = None
        self.user_avatar_mtime = 0.0
        self.user_avatar_sm = None
        self.user_avatar_lg = None
        self._refresh_user_avatar()

        # Interactive hitboxes in expanded view
        self.hit_prev = None
        self.hit_toggle = None
        self.hit_next = None
        self.hit_seek = None

        self.position_window()
        self.connect("realize", self._on_realize)
        self._bt_dbus_active = self._start_bt_dbus_monitor()
        self.start_watchers()
        self._start_dbus_monitor()
        GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, self._on_sigusr1)
        GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR2, self._on_sigusr2)
        GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGHUP, self._on_sighup)

    def is_bottom(self):
        return self.polybar_mode == "bottom"

    def position_window(self):
        """Pin canvas to top-center or bottom-center according to polybar_mode."""
        display = Gdk.Display.get_default()
        if display is None:
            return
        mon = display.get_primary_monitor() or display.get_monitor(0)
        if mon is None:
            return
        geo = mon.get_geometry()
        x = geo.x + (geo.width - CANVAS_W) // 2
        y = (geo.y + geo.height - CANVAS_H) if self.is_bottom() else geo.y
        self.move(x, y)

    def _on_realize(self, _widget):
        self.update_input_shape()

    def current_pill_rect(self):
        pill_x = (CANVAS_W - self.cur_w) / 2.0
        pill_y = (CANVAS_H - self.cur_h) if self.is_bottom() else 0.0
        return pill_x, pill_y, self.cur_w, self.cur_h

    def _raise_window(self):
        gdk_win = self.get_window()
        if gdk_win is not None:
            gdk_win.raise_()

    def update_input_shape(self):
        """Restrict X11 pointer input to the visible pill so outside clicks pass through."""
        gdk_win = self.get_window()
        if gdk_win is None:
            return
        visible = self.get_visible()
        if not visible:
            state = (False, None)
            if self._last_input_state == state:
                return
            self._last_input_state = state
            gdk_win.input_shape_combine_region(cairo.Region(), 0, 0)
            return
        px, py, pw, ph = self.current_pill_rect()
        rect_tuple = (int(px), int(py), max(1, int(round(pw))), max(1, int(round(ph))))
        state = (True, rect_tuple)
        if self._last_input_state == state:
            return
        self._last_input_state = state
        rect = cairo.RectangleInt(*rect_tuple)
        gdk_win.input_shape_combine_region(cairo.Region(rect), 0, 0)

    # -----------------------------------------------------------------------
    # Mode & Animation Control
    # -----------------------------------------------------------------------

    def effective_position_sec(self):
        """Return interpolated track position in seconds."""
        player = self.active_player
        if not player:
            return 0.0
        pos_sec = player.get("position", 0) / 1_000_000.0
        if player.get("status") == "Playing":
            pos_sec += max(0.0, time.time() - self.pos_sync_time)
            length = player.get("length", 0)
            if length > 0:
                pos_sec = min(pos_sec, length / 1_000_000.0)
        return max(0.0, pos_sec)

    def has_active_hud(self):
        return self.hud is not None and time.time() < self.hud_until

    def has_active_usb(self):
        return self.usb_hud is not None and (self.usb_hovered or time.time() < self.usb_until)

    def has_active_notif(self):
        return self.notif is not None and (self.notif_hovered or time.time() < self.notif_until)

    def recompute_target(self, raise_win=True):
        """Decide visibility and target geometry from current state."""
        prev_cava = self.cava_want
        if self.fullscreen:
            self.cava_want = False
            if prev_cava:
                self._cava_event.set()
            self.hovered = False
            self.notif_hovered = False
            self.closing = False
            self.island_alpha = 0.0
            self.tgt_alpha = 0.0
            self._sync_clock_timer(False)
            self._stop_anim()
            if self.get_visible():
                self.hide()
                self.update_input_shape()
            return

        hud_on = self.has_active_hud()
        if not hud_on:
            self.hud = None

        usb_on = self.has_active_usb()
        if not usb_on:
            self.usb_hud = None
            self.usb_hovered = False

        notif_on = self.has_active_notif()
        if not notif_on:
            self.notif = None
            self.notif_hovered = False

        player = self.active_player
        is_playing = bool(player and player.get("status") == "Playing")
        if player is None and self.page == "media":
            self.page = "clock"
        show_controls = self.page == "controls"
        show_user = self.page == "user"
        show_notifs = self.page == "notifs"
        show_clock = self.page == "clock" or (player is None and not show_controls and not show_user and not show_notifs)

        if hud_on:
            self.cava_want = False
            self.tgt_w, self.tgt_h, self.tgt_r = HUD_W, HUD_H, HUD_R
            self.tgt_expand = 0.0
            want_visible = True
        elif usb_on:
            self.cava_want = False
            self.tgt_w, self.tgt_h, self.tgt_r = USB_HUD_W, USB_HUD_H, USB_HUD_R
            self.tgt_expand = 0.0
            want_visible = True
        elif notif_on:
            self.cava_want = False
            if self.notif.get("dnd"):
                self.tgt_w, self.tgt_h, self.tgt_r = NOTIF_DND_W, NOTIF_DND_H, NOTIF_DND_R
            else:
                self.tgt_w, self.tgt_h, self.tgt_r = NOTIF_EXP_W, NOTIF_EXP_H, NOTIF_EXP_R
            self.tgt_expand = 0.0
            want_visible = True
        elif show_controls:
            self.cava_want = False
            if self.hovered:
                self.tgt_w, self.tgt_h, self.tgt_r = CTRL_EXPANDED_W, CTRL_EXPANDED_H, CTRL_EXPANDED_R
                self.tgt_expand = 1.0
            else:
                self.tgt_w, self.tgt_h, self.tgt_r = CTRL_COLLAPSED_W, CTRL_COLLAPSED_H, CTRL_COLLAPSED_R
                self.tgt_expand = 0.0
            want_visible = True
        elif show_user:
            self.cava_want = False
            if self.hovered:
                self.tgt_w, self.tgt_h, self.tgt_r = USER_EXPANDED_W, USER_EXPANDED_H, USER_EXPANDED_R
                self.tgt_expand = 1.0
            else:
                self.tgt_w, self.tgt_h, self.tgt_r = USER_COLLAPSED_W, USER_COLLAPSED_H, USER_COLLAPSED_R
                self.tgt_expand = 0.0
            want_visible = True
        elif show_notifs:
            self.cava_want = False
            if self.hovered:
                self.tgt_w, self.tgt_h, self.tgt_r = NOTIFS_EXPANDED_W, NOTIFS_EXPANDED_H, NOTIFS_EXPANDED_R
                self.tgt_expand = 1.0
            else:
                self.tgt_w, self.tgt_h, self.tgt_r = NOTIFS_COLLAPSED_W, NOTIFS_COLLAPSED_H, NOTIFS_COLLAPSED_R
                self.tgt_expand = 0.0
            want_visible = True
        elif show_clock:
            self.cava_want = False
            if self.hovered:
                self.tgt_w, self.tgt_h, self.tgt_r = CLOCK_EXPANDED_W, CLOCK_EXPANDED_H, CLOCK_EXPANDED_R
                self.tgt_expand = 1.0
            else:
                self.tgt_w, self.tgt_h, self.tgt_r = CLOCK_COLLAPSED_W, CLOCK_COLLAPSED_H, CLOCK_COLLAPSED_R
                self.tgt_expand = 0.0
            want_visible = True
        elif player is not None:
            self.cava_want = is_playing
            if self.hovered:
                exp_h = EXPANDED_LYRICS_H if self.lyrics_lines else EXPANDED_H
                self.tgt_w, self.tgt_h, self.tgt_r = EXPANDED_W, exp_h, EXPANDED_R
                self.tgt_expand = 1.0
            else:
                self.tgt_w, self.tgt_h, self.tgt_r = COLLAPSED_W, COLLAPSED_H, COLLAPSED_R
                self.tgt_expand = 0.0
            want_visible = True
        else:
            self.cava_want = False
            self.hovered = False
            want_visible = False

        if self.cava_want != prev_cava:
            self._cava_event.set()

        self._sync_clock_timer(want_visible and not hud_on and not usb_on and not notif_on and show_clock)

        if not want_visible:
            if self.get_visible():
                self.closing = True
                self.tgt_w = 28.0
                self.tgt_h = 12.0
                self.tgt_r = 6.0
                self.tgt_expand = 0.0
                self.tgt_alpha = 0.0
                self._ensure_anim()
                self.drawing_area.queue_draw()
            else:
                self.closing = False
                self._stop_anim()
            return

        self.closing = False
        self.tgt_alpha = 1.0

        if not self.get_visible():
            self.cur_w, self.cur_h, self.cur_r = 36.0, 14.0, 7.0
            self.expand_t = 0.0
            self.island_alpha = 0.0
            self.position_window()
            self.show_all()
            self._raise_window()
            self.update_input_shape()
            self._ensure_anim()
            self.drawing_area.queue_draw()
            return

        if raise_win:
            self._raise_window()
        self._ensure_anim()
        self.drawing_area.queue_draw()

    def _ensure_anim(self, interval_ms=16):
        if self.anim_timer_id is None:
            self._last_anim_time = time.monotonic()
            self._anim_interval_ms = interval_ms
            self.anim_timer_id = GLib.timeout_add(
                interval_ms, self._on_anim_tick, priority=GLib.PRIORITY_HIGH
            )
        elif interval_ms < self._anim_interval_ms:
            GLib.source_remove(self.anim_timer_id)
            self._anim_interval_ms = interval_ms
            self.anim_timer_id = GLib.timeout_add(
                interval_ms, self._on_anim_tick, priority=GLib.PRIORITY_HIGH
            )

    def _stop_anim(self):
        if self.anim_timer_id is not None:
            GLib.source_remove(self.anim_timer_id)
            self.anim_timer_id = None

    def _queue_pill_draw(self):
        px, py, pw, ph = self.current_pill_rect()
        self.drawing_area.queue_draw_area(
            max(0, int(px) - 2),
            max(0, int(py) - 2),
            int(pw) + 4,
            int(ph) + 4,
        )

    def _on_anim_tick(self):
        """Frame-rate-independent ease-out interpolation; adapts interval & stops when settled."""
        now = time.monotonic()
        dt = max(0.001, min(0.15, now - self._last_anim_time))
        self._last_anim_time = now

        # Match 60fps per-frame factors (0.28, 0.45, 0.25) across any frame rate
        geom_alpha = 1.0 - math.exp(-19.7 * dt)
        cava_up_alpha = 1.0 - math.exp(-35.8 * dt)
        cava_down_alpha = 1.0 - math.exp(-17.3 * dt)

        geom_moving = (
            abs(self.tgt_w - self.cur_w) >= 0.5
            or abs(self.tgt_h - self.cur_h) >= 0.5
            or abs(self.tgt_r - self.cur_r) >= 0.5
            or abs(self.tgt_expand - self.expand_t) >= 0.02
            or abs(self.tgt_alpha - self.island_alpha) >= 0.03
        )
        if geom_moving:
            self.cur_w += (self.tgt_w - self.cur_w) * geom_alpha
            self.cur_h += (self.tgt_h - self.cur_h) * geom_alpha
            self.cur_r += (self.tgt_r - self.cur_r) * geom_alpha
            self.expand_t += (self.tgt_expand - self.expand_t) * geom_alpha
            self.island_alpha += (self.tgt_alpha - self.island_alpha) * geom_alpha

        cava_moving = False
        if self.cava_want:
            for i in range(CAVA_BAR_COUNT):
                diff = self.cava_targets[i] - self.cava_bars[i]
                if abs(diff) > 0.01:
                    self.cava_bars[i] += diff * cava_up_alpha
                    cava_moving = True
                else:
                    self.cava_bars[i] = self.cava_targets[i]
        else:
            for i in range(CAVA_BAR_COUNT):
                diff = 0.12 - self.cava_bars[i]
                if abs(diff) > 0.01:
                    self.cava_bars[i] += diff * cava_down_alpha
                    cava_moving = True
                else:
                    self.cava_bars[i] = 0.12

        notif_anim = bool(self.has_active_notif() and not self.notif.get("dnd") and not self.notif_hovered)

        still_geom_moving = (
            abs(self.tgt_w - self.cur_w) >= 0.5
            or abs(self.tgt_h - self.cur_h) >= 0.5
            or abs(self.tgt_r - self.cur_r) >= 0.5
            or abs(self.tgt_expand - self.expand_t) >= 0.02
            or abs(self.tgt_alpha - self.island_alpha) >= 0.03
        )

        if not still_geom_moving and not cava_moving and not notif_anim:
            self.cur_w = self.tgt_w
            self.cur_h = self.tgt_h
            self.cur_r = self.tgt_r
            self.expand_t = self.tgt_expand
            self.island_alpha = self.tgt_alpha
            self.anim_timer_id = None
            if self.closing:
                self.closing = False
                if self.get_visible():
                    self.hide()
                    self.update_input_shape()
                return False
            self.update_input_shape()
            self.drawing_area.queue_draw()
            return False

        self.update_input_shape()
        if still_geom_moving:
            self.drawing_area.queue_draw()
            want_ms = 16
        else:
            self._queue_pill_draw()
            want_ms = 33 if cava_moving else 66

        if want_ms != self._anim_interval_ms:
            self._anim_interval_ms = want_ms
            self.anim_timer_id = GLib.timeout_add(
                want_ms, self._on_anim_tick, priority=GLib.PRIORITY_HIGH
            )
            return False

        return True

    # -----------------------------------------------------------------------
    # Hover, Click & Scroll Handlers
    # -----------------------------------------------------------------------

    def on_enter(self, _widget, _event):
        if self.leave_timer_id is not None:
            GLib.source_remove(self.leave_timer_id)
            self.leave_timer_id = None
        if not self.has_active_hud():
            if self.has_active_usb():
                self.usb_hovered = True
                if self.usb_timer_id is not None:
                    GLib.source_remove(self.usb_timer_id)
                    self.usb_timer_id = None
            elif self.has_active_notif():
                if not self.notif.get("dnd"):
                    self.notif_hovered = True
                    if self.notif_timer_id is not None:
                        GLib.source_remove(self.notif_timer_id)
                        self.notif_timer_id = None
            elif not self.hovered:
                self.hovered = True
                if self.page == "controls":
                    self._refresh_controls_async()
                self.recompute_target()
        return False

    def on_leave(self, _widget, _event):
        if self.leave_timer_id is not None:
            GLib.source_remove(self.leave_timer_id)
        self.leave_timer_id = GLib.timeout_add(160, self._check_pointer_left)
        return False

    def _check_pointer_left(self):
        self.leave_timer_id = None
        if not self.get_visible():
            self.hovered = False
            self.notif_hovered = False
            return False
        px, py = self.drawing_area.get_pointer()
        pill_x, pill_y, pill_w, pill_h = self.current_pill_rect()
        inside = (pill_x - 2 <= px <= pill_x + pill_w + 2) and (pill_y <= py <= pill_y + pill_h + 2)
        if not inside:
            self.hovered = False
            self.hover_btn = None
            if self.usb_hovered:
                self.usb_hovered = False
                if self.usb_hud is not None:
                    self.usb_until = time.time() + 1.5
                    if self.usb_timer_id is not None:
                        GLib.source_remove(self.usb_timer_id)
                    self.usb_timer_id = GLib.timeout_add(1550, self._on_usb_expire)
            if self.notif_hovered:
                self.notif_hovered = False
                if self.notif is not None:
                    self.notif_until = time.time() + 1.2
                    self.notif_duration = 1.2
                    if self.notif_timer_id is not None:
                        GLib.source_remove(self.notif_timer_id)
                    self.notif_timer_id = GLib.timeout_add(1250, self._on_notif_expire)
            self.recompute_target()
        return False

    def _sync_clock_timer(self, active):
        if active and self.clock_timer_id is None:
            self.clock_timer_id = GLib.timeout_add(1000, self._on_clock_tick)
        elif not active and self.clock_timer_id is not None:
            GLib.source_remove(self.clock_timer_id)
            self.clock_timer_id = None

    def _on_clock_tick(self):
        if self.get_visible() and not self.has_active_hud() and not self.has_active_notif():
            fmt = "%H:%M:%S" if self.hovered else "%H:%M"
            cur_str = time.strftime(fmt)
            if cur_str != self._last_clock_str:
                self._last_clock_str = cur_str
                self.drawing_area.queue_draw()
        return True

    def _on_sigusr1(self):
        self.toggle_clock_view()
        return True

    def _on_sigusr2(self):
        self.toggle_controls_view()
        return True

    def _read_polybar_mode(self):
        try:
            with open(POLYBAR_MODE_FILE, "r") as f:
                return f.read().strip() or "top"
        except OSError:
            return "top"

    def _on_sighup(self):
        self.polybar_hidden = os.path.exists(POLYBAR_HIDDEN_FILE)
        self.polybar_mode = self._read_polybar_mode()
        self.position_window()
        if self.get_visible():
            self.update_input_shape()
            self._raise_window()
            GLib.timeout_add(150, self._raise_once)
            self.drawing_area.queue_draw()
        return True

    def _raise_once(self):
        if self.get_visible():
            self._raise_window()
        return False

    def toggle_clock_view(self):
        """Toggle Clock view even when no media is active (via SIGUSR1 / --toggle-clock)."""
        if self.active_player is not None:
            self.clock_pinned = False
            self.page = "clock" if self.page != "clock" else "media"
        else:
            if self.clock_pinned and self.page == "clock":
                self.clock_pinned = False
                self.page = "media"
                self.hovered = False
            else:
                self.clock_pinned = True
                self.page = "clock"
        self.recompute_target()

    def toggle_controls_view(self):
        """Toggle Control Center view even when no media is active (via SIGUSR2 / --toggle-controls)."""
        if self.active_player is not None:
            self.clock_pinned = False
            self.page = "controls" if self.page != "controls" else "media"
        else:
            if self.clock_pinned and self.page == "controls":
                self.clock_pinned = False
                self.page = "media"
                self.hovered = False
            else:
                self.clock_pinned = True
                self.page = "controls"
        if self.page == "controls":
            self._refresh_controls_async()
        self.recompute_target()

    def _refresh_controls_async(self):
        def worker():
            wifi_on = True
            wifi_ssid = ""
            try:
                res = subprocess.run(["nmcli", "radio", "wifi"], capture_output=True, text=True, timeout=0.8)
                wifi_on = "enabled" in res.stdout.lower()
                if wifi_on:
                    r2 = subprocess.run(["nmcli", "-t", "-f", "active,ssid", "dev", "wifi"], capture_output=True, text=True, timeout=0.8)
                    for ln in r2.stdout.splitlines():
                        if ln.startswith("yes:"):
                            wifi_ssid = ln.split(":", 1)[1].strip()
                            break
            except Exception:
                pass

            bt_on = False
            try:
                res = subprocess.run(["bluetoothctl", "show"], capture_output=True, text=True, timeout=0.8)
                bt_on = "powered: yes" in res.stdout.lower()
            except Exception:
                pass

            dnd_on = is_dnd_paused()
            vol, vol_muted = get_volume_state()
            bright = get_brightness_percent()

            new_state = {
                "wifi_on": wifi_on,
                "wifi_ssid": wifi_ssid,
                "bt_on": bt_on,
                "dnd_on": dnd_on,
                "caffeine_on": self.caffeine_on,
                "vol": 0 if vol is None else vol,
                "vol_muted": bool(vol_muted),
                "bright": 50 if bright is None else bright,
            }

            def apply():
                self.ctrl_state = new_state
                if self.get_visible() and self.page == "controls":
                    self.drawing_area.queue_draw()
                return False

            GLib.idle_add(apply)

        threading.Thread(target=worker, daemon=True).start()

    def _toggle_control_item(self, key):
        if key == "wifi":
            nxt = not self.ctrl_state.get("wifi_on", True)
            self.ctrl_state["wifi_on"] = nxt
            cmd = ["nmcli", "radio", "wifi", "on" if nxt else "off"]
        elif key == "bt":
            nxt = not self.ctrl_state.get("bt_on", False)
            self.ctrl_state["bt_on"] = nxt
            cmd = ["bluetoothctl", "power", "on" if nxt else "off"]
        elif key == "dnd":
            nxt = not self.ctrl_state.get("dnd_on", False)
            self.ctrl_state["dnd_on"] = nxt
            cmd = ["dunstctl", "set-paused", "toggle"]
        elif key == "caffeine":
            self.caffeine_on = not self.caffeine_on
            self.ctrl_state["caffeine_on"] = self.caffeine_on
            if self.caffeine_on:
                cmd = ["sh", "-c", "xset s off -dpms"]
            else:
                cmd = ["sh", "-c", "xset s on +dpms"]
        else:
            return
        self.drawing_area.queue_draw()

        def run_cmd():
            try:
                subprocess.run(cmd, capture_output=True, timeout=2.0)
            except Exception:
                pass
            time.sleep(0.25)
            self._refresh_controls_async()

        threading.Thread(target=run_cmd, daemon=True).start()

    def _handle_swipe(self, vertical_up=False, direction=1):
        now = time.time()
        if now - self.last_swipe_time < SWIPE_COOLDOWN:
            return
        self.last_swipe_time = now

        if self.has_active_usb() and not self.has_active_hud():
            hit = self._hit_test(event.x, event.y)
            usb = self.usb_hud
            self.usb_hud = None
            self.usb_hovered = False
            if self.usb_timer_id is not None:
                GLib.source_remove(self.usb_timer_id)
                self.usb_timer_id = None
            self.recompute_target()
            if hit == "usb_open" and usb:
                self._usb_open_action(usb)
            elif hit == "usb_eject" and usb:
                self._usb_eject_action(usb)
            return True

        if self.has_active_notif() and not self.has_active_hud():
            self.notif = None
            self.notif_hovered = False
            if self.notif_timer_id is not None:
                GLib.source_remove(self.notif_timer_id)
                self.notif_timer_id = None
            self.recompute_target()
            return

        if vertical_up:
            if self.clock_pinned and self.active_player is None:
                self.clock_pinned = False
                self.hovered = False
                self.recompute_target()
            elif self.hovered:
                self.hovered = False
                self.recompute_target()
            return

        order = (
            ["media", "clock", "controls", "user", "notifs"]
            if self.active_player is not None
            else ["clock", "controls", "user", "notifs"]
        )
        idx = order.index(self.page) if self.page in order else 0
        self.page = order[(idx + direction) % len(order)]
        if self.page == "controls":
            self._refresh_controls_async()
        elif self.page == "user":
            self._refresh_user_avatar()
        self.recompute_target()

    def _hit_test(self, x, y):
        if self.has_active_usb() and not self.has_active_hud():
            for name, rect in self.usb_hits.items():
                if rect is not None:
                    x1, y1, x2, y2 = rect
                    if x1 <= x <= x2 and y1 <= y <= y2:
                        return name
            return None
        if self.expand_t < 0.7 or self.has_active_hud() or self.has_active_notif():
            return None
        if self.page == "controls":
            for name, rect in self.ctrl_hits.items():
                if rect is not None:
                    x1, y1, x2, y2 = rect
                    if x1 <= x <= x2 and y1 <= y <= y2:
                        return name
            return None
        if self.page == "notifs":
            if self.hit_notifs_clear is not None:
                x1, y1, x2, y2 = self.hit_notifs_clear
                if x1 <= x <= x2 and y1 <= y <= y2:
                    return "notifs_clear"
            return None
        if self.page in ("clock", "user"):
            return None
        for name, rect in (
            ("prev", self.hit_prev),
            ("toggle", self.hit_toggle),
            ("next", self.hit_next),
            ("seek", self.hit_seek),
        ):
            if rect is not None:
                x1, y1, x2, y2 = rect
                if x1 <= x <= x2 and y1 <= y <= y2:
                    return name
        return None

    def on_motion(self, _widget, event):
        if self.drag_active and not self.drag_triggered and not self.drag_ignore:
            dx = event.x - self.drag_start_x
            dy = event.y - self.drag_start_y
            if abs(dx) >= 36.0 and abs(dx) > abs(dy):
                self.drag_triggered = True
                self._handle_swipe(vertical_up=False, direction=-1 if dx > 0 else 1)
                return True
            if dy <= -22.0 and abs(dy) > abs(dx):
                self.drag_triggered = True
                self._handle_swipe(vertical_up=True)
                return True

        btn = self._hit_test(event.x, event.y)
        if btn != self.hover_btn:
            self.hover_btn = btn
            self.drawing_area.queue_draw()
        return False

    def on_button_press(self, _widget, event):
        if event.button == 3:
            self._handle_swipe()
            return True
        if event.button != 1:
            return False
        hit = self._hit_test(event.x, event.y)
        self.drag_active = True
        self.drag_start_x = event.x
        self.drag_start_y = event.y
        self.drag_triggered = False
        self.drag_ignore = hit in ("prev", "toggle", "next", "seek", "bright_bar", "vol_bar")
        return True

    def on_button_release(self, _widget, event):
        if event.button != 1:
            return False
        was_triggered = self.drag_triggered
        self.drag_active = False
        self.drag_triggered = False
        self.drag_ignore = False
        if was_triggered:
            return True

        if self.has_active_usb() and not self.has_active_hud():
            hit = self._hit_test(event.x, event.y)
            usb = self.usb_hud
            self.usb_hud = None
            self.usb_hovered = False
            if self.usb_timer_id is not None:
                GLib.source_remove(self.usb_timer_id)
                self.usb_timer_id = None
            self.recompute_target()
            if hit == "usb_open" and usb:
                self._usb_open_action(usb)
            elif hit == "usb_eject" and usb:
                self._usb_eject_action(usb)
            return True

        if self.has_active_notif() and not self.has_active_hud():
            self.notif = None
            self.notif_hovered = False
            if self.notif_timer_id is not None:
                GLib.source_remove(self.notif_timer_id)
                self.notif_timer_id = None
            self.recompute_target()
            return True

        if self.page == "controls":
            if self.expand_t < 0.7:
                self.hovered = True
                self._refresh_controls_async()
                self.recompute_target()
                return True
            hit = self._hit_test(event.x, event.y)
            if hit in ("wifi", "bt", "dnd", "caffeine"):
                self._toggle_control_item(hit)
                return True
            if hit == "bright_bar" and self.ctrl_hits.get("bright_bar"):
                x1, _, x2, _ = self.ctrl_hits["bright_bar"]
                pct = max(5, min(100, round((event.x - x1) * 100 / max(1.0, x2 - x1))))
                self.ctrl_state["bright"] = pct
                self.drawing_area.queue_draw()
                subprocess.Popen(["brightnessctl", "set", f"{pct}%"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                return True
            if hit == "vol_bar" and self.ctrl_hits.get("vol_bar"):
                x1, _, x2, _ = self.ctrl_hits["vol_bar"]
                pct = max(0, min(100, round((event.x - x1) * 100 / max(1.0, x2 - x1))))
                self.ctrl_state["vol"] = pct
                self.ctrl_state["vol_muted"] = (pct == 0)
                self.drawing_area.queue_draw()
                subprocess.Popen(["pactl", "set-sink-volume", "@DEFAULT_SINK@", f"{pct}%"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                return True
            return True

        if self.page == "notifs":
            if self.expand_t >= 0.7 and self._hit_test(event.x, event.y) == "notifs_clear":
                self.notif_history.clear()
                self.drawing_area.queue_draw()
                return True
            self.hovered = not self.hovered
            self.recompute_target()
            return True

        if self.page in ("clock", "user") or self.active_player is None:
            self.hovered = not self.hovered
            self.recompute_target()
            return True

        if not self.active_player:
            return False
        pname = self.active_player["name"]
        if self.expand_t < 0.7:
            self._run_playerctl(pname, ["play-pause"])
            return True

        hit = self._hit_test(event.x, event.y)
        if hit == "prev":
            self._run_playerctl(pname, ["previous"])
        elif hit == "toggle":
            self._run_playerctl(pname, ["play-pause"])
        elif hit == "next":
            self._run_playerctl(pname, ["next"])
        elif hit == "seek" and self.hit_seek is not None:
            length = self.active_player.get("length", 0)
            if length > 0:
                sx1, _, sx2, _ = self.hit_seek
                ratio = max(0.0, min(1.0, (event.x - sx1) / max(1.0, sx2 - sx1)))
                target_sec = ratio * (length / 1_000_000.0)
                self._run_playerctl(pname, ["position", f"{target_sec:.1f}"])
        return True

    def on_scroll(self, _widget, event):
        if event.direction == Gdk.ScrollDirection.LEFT:
            self._handle_swipe(direction=-1)
            return True
        if event.direction == Gdk.ScrollDirection.RIGHT:
            self._handle_swipe(direction=1)
            return True
        if bool(event.state & Gdk.ModifierType.SHIFT_MASK):
            d = -1 if event.direction == Gdk.ScrollDirection.UP else 1
            self._handle_swipe(direction=d)
            return True
        if event.direction == Gdk.ScrollDirection.SMOOTH:
            dx, dy = event.get_scroll_deltas()
            if abs(dx) > abs(dy) and abs(dx) >= 0.35:
                self._handle_swipe(direction=1 if dx > 0 else -1)
                return True
            delta = "+5%" if dy < 0 else ("-5%" if dy > 0 else None)
        elif event.direction == Gdk.ScrollDirection.UP:
            delta = "+5%"
        elif event.direction == Gdk.ScrollDirection.DOWN:
            delta = "-5%"
        else:
            delta = None

        if delta:
            subprocess.Popen(
                ["pactl", "set-sink-volume", "@DEFAULT_SINK@", delta],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        return True

    def _run_playerctl(self, player_name, args):
        subprocess.Popen(
            ["playerctl", "-p", player_name, *args],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

    # -----------------------------------------------------------------------
    # Cairo Drawing
    # -----------------------------------------------------------------------

    def on_draw(self, _widget, cr):
        cr.set_operator(cairo.OPERATOR_CLEAR)
        cr.paint()
        cr.set_operator(cairo.OPERATOR_OVER)

        px, py, pw, ph = self.current_pill_rect()
        pr = self.cur_r
        seamless = (not self.polybar_hidden) and (self.polybar_mode in ("top", "bottom"))
        ear = current_ear(ph, pr) if seamless else 0.0
        a = max(0.0, min(1.0, self.island_alpha))
        path_fn = notch_path_bottom if self.is_bottom() else notch_path

        # Base notch shape (seamless with Polybar #1a1b26 + concave fillets)
        path_fn(cr, px, py, pw, ph, pr, ear=ear)
        cr.set_source_rgba(BG_COLOR[0], BG_COLOR[1], BG_COLOR[2], BG_COLOR[3] * a)
        cr.fill()

        if a <= 0.01:
            return False

        # Clip contents inside notch
        cr.save()
        path_fn(cr, px, py, pw, ph, pr, ear=ear)
        cr.clip()

        fade_group = a < 0.99
        if fade_group:
            cr.push_group()

        if self.has_active_hud():
            self._draw_hud(cr, px, py, pw, ph)
        elif self.has_active_usb():
            self._draw_usb_hud(cr, px, py, pw, ph)
        elif self.has_active_notif():
            self._draw_notification(cr, px, py, pw, ph)
        elif self.page == "controls":
            if self.expand_t < 0.35:
                alpha = max(0.0, 1.0 - self.expand_t / 0.35)
                self._draw_controls_collapsed(cr, px, py, pw, ph, alpha)
            if self.expand_t > 0.2:
                alpha = min(1.0, (self.expand_t - 0.2) / 0.8)
                self._draw_controls_expanded(cr, px, py, pw, ph, alpha)
        elif self.page == "user":
            if self.expand_t < 0.35:
                alpha = max(0.0, 1.0 - self.expand_t / 0.35)
                self._draw_user_collapsed(cr, px, py, pw, ph, alpha)
            if self.expand_t > 0.2:
                alpha = min(1.0, (self.expand_t - 0.2) / 0.8)
                self._draw_user_expanded(cr, px, py, pw, ph, alpha)
        elif self.page == "notifs":
            if self.expand_t < 0.35:
                alpha = max(0.0, 1.0 - self.expand_t / 0.35)
                self._draw_notifs_collapsed(cr, px, py, pw, ph, alpha)
            if self.expand_t > 0.2:
                alpha = min(1.0, (self.expand_t - 0.2) / 0.8)
                self._draw_notifs_expanded(cr, px, py, pw, ph, alpha)
        elif self.page == "clock" or self.active_player is None:
            if self.expand_t < 0.35:
                alpha = max(0.0, 1.0 - self.expand_t / 0.35)
                self._draw_clock_collapsed(cr, px, py, pw, ph, alpha)
            if self.expand_t > 0.2:
                alpha = min(1.0, (self.expand_t - 0.2) / 0.8)
                self._draw_clock_expanded(cr, px, py, pw, ph, alpha)
        elif self.active_player is not None:
            if self.expand_t < 0.35:
                alpha = max(0.0, 1.0 - self.expand_t / 0.35)
                self._draw_collapsed_media(cr, px, py, pw, ph, alpha)
            if self.expand_t > 0.2:
                alpha = min(1.0, (self.expand_t - 0.2) / 0.8)
                self._draw_expanded_media(cr, px, py, pw, ph, alpha)

        if fade_group:
            cr.pop_group_to_source()
            cr.paint_with_alpha(a)

        cr.restore()
        return False

    def _draw_cava_bars(self, cr, x, center_y, max_h, accent_rgba, bar_w=2.4, gap=2.0):
        """Draw 5 smooth rounded vertical Cava bars."""
        cr.save()
        cr.set_source_rgba(*accent_rgba)
        for i, level in enumerate(self.cava_bars):
            lvl = max(0.12, min(1.0, level))
            bh = max(2.5, lvl * max_h)
            bx = x + i * (bar_w + gap)
            by = center_y - bh / 2.0
            rounded_rect_path(cr, bx, by, bar_w, bh, bar_w / 2.0)
            cr.fill()
        cr.restore()
        return CAVA_BAR_COUNT * bar_w + (CAVA_BAR_COUNT - 1) * gap

    def _draw_hud(self, cr, px, py, pw, ph):
        hud = self.hud
        if not hud:
            return
        accent = hud["accent"]
        icon = hud["icon"]
        label = hud["label"]
        pct = hud.get("pct")

        cy = py + ph / 2.0
        draw_centered_glyph(cr, icon, px + 18.0, cy, 9.0, hex_to_rgba(accent, 1.0))

        if pct is not None:
            pct_str = hud.get("pct_label") or f"{pct}%"
            tw, _ = draw_text(cr, pct_str, px + 34.0, cy, 8.0, hex_to_rgba(FG_HEX, 1.0), ink_vcenter=True)
            bar_x = px + 42.0 + tw
            bar_w = max(40.0, (px + pw - 12.0) - bar_x)
            bar_y = cy - 2.5
            rounded_rect_path(cr, bar_x, bar_y, bar_w, 5.0, 2.5)
            cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, 1.0))
            cr.fill()
            fill_w = max(4.0, bar_w * max(0.0, min(1.0, pct / 100.0)))
            rounded_rect_path(cr, bar_x, bar_y, fill_w, 5.0, 2.5)
            cr.set_source_rgba(*hex_to_rgba(accent, 1.0))
            cr.fill()
        else:
            draw_text(
                cr,
                label,
                px + 34.0,
                cy,
                8.0,
                hex_to_rgba(FG_HEX, 1.0),
                max_w=pw - 46.0,
                ink_vcenter=True,
            )

    def _draw_usb_hud(self, cr, px, py, pw, ph):
        usb = self.usb_hud
        if not usb:
            return
        alpha = min(1.0, max(0.0, (ph - 18.0) / (USB_HUD_H - 18.0)))
        if alpha <= 0.02:
            return

        cy = py + ph / 2.0
        pad_x = 12.0
        ico_size = 30.0
        ico_x = px + pad_x
        ico_y = cy - ico_size / 2.0

        rounded_rect_path(cr, ico_x, ico_y, ico_size, ico_size, 8.0)
        cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
        cr.fill()
        draw_centered_glyph(cr, "󰕓", ico_x + ico_size / 2.0, cy, 13.0, hex_to_rgba(CYAN_HEX, alpha))

        # Action buttons on right: Open & Eject
        btn_h = 24.0
        btn_y = cy - btn_h / 2.0
        eject_w = 50.0
        open_w = 48.0
        eject_x = px + pw - pad_x - eject_w
        open_x = eject_x - 6.0 - open_w
        self.usb_hits = {
            "usb_open": (open_x, btn_y, open_x + open_w, btn_y + btn_h),
            "usb_eject": (eject_x, btn_y, eject_x + eject_w, btn_y + btn_h),
        }

        for key, bx, bw, label, col in (
            ("usb_open", open_x, open_w, "Open", BLUE_HEX),
            ("usb_eject", eject_x, eject_w, "Eject", RED_HEX),
        ):
            hov = self.hover_btn == key
            rounded_rect_path(cr, bx, btn_y, bw, btn_h, 7.0)
            cr.set_source_rgba(*hex_to_rgba(col, alpha * (0.28 if hov else 0.16)))
            cr.fill_preserve()
            cr.set_source_rgba(*hex_to_rgba(col, alpha * (0.85 if hov else 0.45)))
            cr.set_line_width(1.0)
            cr.stroke()
            draw_text(
                cr,
                label,
                bx + 4.0,
                cy,
                7.2,
                hex_to_rgba(col, alpha),
                max_w=bw - 8.0,
                bold=True,
                align_center=True,
                ink_vcenter=True,
            )

        tx = ico_x + ico_size + 10.0
        tw = max(40.0, open_x - tx - 8.0)
        draw_text(cr, usb["label"], tx, py + 11.0, 8.2, hex_to_rgba(FG_HEX, alpha), max_w=tw, bold=True)
        sub = "Mounted" if usb.get("mountpoint") else "USB Drive"
        draw_text(cr, sub, tx, py + 27.0, 7.0, hex_to_rgba(CYAN_HEX, alpha), max_w=tw)

    def _draw_notification(self, cr, px, py, pw, ph):
        notif = self.notif
        if not notif:
            return

        if notif.get("dnd"):
            cy = py + ph / 2.0
            draw_centered_glyph(cr, "󰂛", px + 14.0, cy, 8.5, hex_to_rgba(RED_HEX, 0.85))
            app = notif.get("app", "")
            summary = notif.get("summary", "") or notif.get("body", "")
            line = f"{app}: {summary}" if app and summary else (summary or app)
            draw_text(
                cr,
                line,
                px + 26.0,
                cy,
                7.5,
                hex_to_rgba(FG_DIM_HEX, 1.0),
                max_w=max(40.0, pw - 36.0),
                vcenter=True,
            )
            return

        alpha = min(1.0, max(0.0, (ph - 24.0) / (NOTIF_EXP_H - 24.0)))
        if alpha <= 0.02:
            return

        accent_hex = notif.get("accent", BLUE_HEX)
        accent_rgba = hex_to_rgba(accent_hex, alpha)
        icon = notif.get("icon", "󰂚")

        pad_x = 14.0
        icon_size = 40.0
        icon_x = px + pad_x
        icon_y = py + (ph - 6.0 - icon_size) / 2.0

        cr.save()
        rounded_rect_path(cr, icon_x, icon_y, icon_size, icon_size, 11.0)
        cr.clip()
        if notif.get("pixbuf") is not None:
            Gdk.cairo_set_source_pixbuf(cr, notif["pixbuf"], icon_x, icon_y)
            cr.paint_with_alpha(alpha)
        else:
            cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
            cr.paint()
            draw_centered_glyph(
                cr,
                icon,
                icon_x + icon_size / 2.0,
                icon_y + icon_size / 2.0,
                15,
                accent_rgba,
            )
        cr.restore()

        text_x = icon_x + icon_size + 12.0
        text_w = max(60.0, (px + pw - pad_x) - text_x)

        app = notif.get("app", "") or "Notification"
        summary = notif.get("summary", "")
        body = notif.get("body", "")

        top_y = py + 12.0
        draw_text(cr, app, text_x, top_y, 7.0, accent_rgba, max_w=text_w, bold=True)
        if summary:
            draw_text(
                cr,
                summary,
                text_x,
                top_y + 13.0,
                8.0,
                hex_to_rgba(FG_HEX, alpha),
                max_w=text_w,
                bold=True,
            )

        if body:
            body_y = top_y + (30.0 if summary else 15.0)
            layout = _make_layout(cr, body, 7.5, max_w=text_w, single_line=False)
            layout.set_wrap(Pango.WrapMode.WORD_CHAR)
            layout.set_height(-2)
            cr.save()
            cr.set_source_rgba(*hex_to_rgba(FG_DIM_HEX, alpha))
            cr.move_to(text_x, body_y)
            PangoCairo.show_layout(cr, layout)
            cr.restore()

        # Subtle bottom remaining-time progress bar
        bar_x = px + pad_x
        bar_w = max(40.0, pw - 2.0 * pad_x)
        bar_y = py + ph - 7.0
        rounded_rect_path(cr, bar_x, bar_y, bar_w, 2.0, 1.0)
        cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
        cr.fill()

        if self.notif_hovered:
            ratio = 1.0
        else:
            remaining = max(0.0, self.notif_until - time.time())
            ratio = max(0.0, min(1.0, remaining / max(0.1, self.notif_duration)))
        if ratio > 0.0:
            fill_w = max(2.0, bar_w * ratio)
            rounded_rect_path(cr, bar_x, bar_y, fill_w, 2.0, 1.0)
            cr.set_source_rgba(*hex_to_rgba(accent_hex, alpha * 0.5))
            cr.fill()

    def _draw_controls_collapsed(self, cr, px, py, pw, ph, alpha):
        cy = py + ph / 2.0
        st = self.ctrl_state
        items = [
            ("󰤨" if st.get("wifi_on") else "󰤭", BLUE_HEX if st.get("wifi_on") else MUTED_HEX),
            ("󰂯" if st.get("bt_on") else "󰂲", CYAN_HEX if st.get("bt_on") else MUTED_HEX),
            ("󰂛" if st.get("dnd_on") else "󰂚", RED_HEX if st.get("dnd_on") else FG_DIM_HEX),
            ("󰅶" if st.get("caffeine_on") else "󰛊", YELLOW_HEX if st.get("caffeine_on") else MUTED_HEX),
        ]
        draw_text(cr, "Controls", px + 14.0, cy, 7.5, hex_to_rgba(FG_HEX, alpha), bold=True, ink_vcenter=True)
        start_x = px + pw - 16.0 - (len(items) - 1) * 20.0
        for idx, (ico, col) in enumerate(items):
            draw_centered_glyph(cr, ico, start_x + idx * 20.0, cy, 8.8, hex_to_rgba(col, alpha))

    def _draw_controls_expanded(self, cr, px, py, pw, ph, alpha):
        st = self.ctrl_state
        pad_x = 14.0
        gap = 6.0
        tile_w = (pw - 2.0 * pad_x - 3.0 * gap) / 4.0
        tile_h = 54.0
        tile_y = py + 12.0

        wifi_sub = (st.get("wifi_ssid") or "On") if st.get("wifi_on") else "Off"
        tiles = [
            ("wifi", "󰤨" if st.get("wifi_on") else "󰤭", "Wi-Fi", wifi_sub, st.get("wifi_on", True), BLUE_HEX),
            ("bt", "󰂯" if st.get("bt_on") else "󰂲", "BT", "On" if st.get("bt_on") else "Off", st.get("bt_on", False), CYAN_HEX),
            ("dnd", "󰂛" if st.get("dnd_on") else "󰂚", "DND", "On" if st.get("dnd_on") else "Off", st.get("dnd_on", False), RED_HEX),
            ("caffeine", "󰅶" if st.get("caffeine_on") else "󰛊", "Awake", "On" if st.get("caffeine_on") else "Off", st.get("caffeine_on", False), YELLOW_HEX),
        ]

        self.ctrl_hits = {}
        for i, (key, ico, title, sub, active, accent) in enumerate(tiles):
            tx = px + pad_x + i * (tile_w + gap)
            self.ctrl_hits[key] = (tx, tile_y, tx + tile_w, tile_y + tile_h)
            is_hover = self.hover_btn == key

            rounded_rect_path(cr, tx, tile_y, tile_w, tile_h, 11.0)
            if active:
                cr.set_source_rgba(*hex_to_rgba(accent, alpha * (0.26 if is_hover else 0.18)))
            else:
                cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha * (1.0 if is_hover else 0.85)))
            cr.fill_preserve()
            if active or is_hover:
                cr.set_source_rgba(*hex_to_rgba(accent if active else BORDER_HEX, alpha * 0.75))
                cr.set_line_width(1.0)
                cr.stroke()
            else:
                cr.new_path()

            ico_col = hex_to_rgba(accent if active else MUTED_HEX, alpha)
            draw_centered_glyph(cr, ico, tx + tile_w / 2.0, tile_y + 15.0, 11.5, ico_col)
            draw_text(
                cr,
                title,
                tx + 4.0,
                tile_y + 32.0,
                7.2,
                hex_to_rgba(FG_HEX if active else FG_DIM_HEX, alpha),
                max_w=tile_w - 8.0,
                bold=True,
                align_center=True,
                ink_vcenter=True,
            )
            draw_text(
                cr,
                sub,
                tx + 4.0,
                tile_y + 44.0,
                6.5,
                hex_to_rgba(accent if active else MUTED_HEX, alpha),
                max_w=tile_w - 8.0,
                align_center=True,
                ink_vcenter=True,
            )

        # Bottom row: Brightness & Volume quick sliders
        row_y = tile_y + tile_h + 12.0
        slider_w = (pw - 2.0 * pad_x - 10.0) / 2.0
        slider_h = 24.0
        sliders = [
            ("bright_bar", px + pad_x, "󰃠", st.get("bright", 50), YELLOW_HEX, False),
            ("vol_bar", px + pad_x + slider_w + 10.0, "" if st.get("vol_muted") else "", st.get("vol", 50), RED_HEX if st.get("vol_muted") else MAGENTA_HEX, st.get("vol_muted", False)),
        ]
        for key, sx, ico, val, accent, muted in sliders:
            rounded_rect_path(cr, sx, row_y, slider_w, slider_h, 9.0)
            cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha * (1.0 if self.hover_btn == key else 0.85)))
            cr.fill()

            cy = row_y + slider_h / 2.0
            draw_centered_glyph(cr, ico, sx + 14.0, cy, 8.8, hex_to_rgba(accent, alpha))
            bar_x = sx + 26.0
            bar_w = max(30.0, slider_w - 64.0)
            bar_y = cy - 2.5
            self.ctrl_hits[key] = (bar_x, row_y, bar_x + bar_w, row_y + slider_h)

            rounded_rect_path(cr, bar_x, bar_y, bar_w, 5.0, 2.5)
            cr.set_source_rgba(0.10, 0.11, 0.15, alpha)
            cr.fill()
            fill_pct = 0 if muted else max(0, min(100, val))
            if fill_pct > 0:
                fill_w = max(4.0, bar_w * (fill_pct / 100.0))
                rounded_rect_path(cr, bar_x, bar_y, fill_w, 5.0, 2.5)
                cr.set_source_rgba(*hex_to_rgba(accent, alpha))
                cr.fill()

            pct_txt = "0%" if muted else f"{val}%"
            draw_text(cr, pct_txt, bar_x + bar_w + 6.0, cy, 7.0, hex_to_rgba(FG_DIM_HEX, alpha), ink_vcenter=True)

    def _draw_clock_collapsed(self, cr, px, py, pw, ph, alpha):
        cy = py + ph / 2.0
        now_t = time.localtime()
        time_str = time.strftime("%H:%M", now_t)
        date_str = time.strftime("%a, %d %b", now_t)

        draw_centered_glyph(cr, "󰥔", px + 18.0, cy, 8.8, hex_to_rgba(MAGENTA_HEX, alpha))
        tw, _ = draw_text(cr, time_str, px + 30.0, cy, 7.8, hex_to_rgba(FG_HEX, alpha), bold=True, ink_vcenter=True)
        dot_x = px + 30.0 + tw + 6.0
        dw, _ = draw_text(cr, "•", dot_x, cy, 7.5, hex_to_rgba(MUTED_HEX, alpha), ink_vcenter=True)
        draw_text(
            cr,
            date_str,
            dot_x + dw + 6.0,
            cy,
            7.5,
            hex_to_rgba(FG_DIM_HEX, alpha),
            max_w=max(30.0, (px + pw - 10.0) - (dot_x + dw + 6.0)),
            ink_vcenter=True,
        )

    def _draw_clock_expanded(self, cr, px, py, pw, ph, alpha):
        now_t = time.localtime()
        time_str = time.strftime("%H:%M:%S", now_t)
        date_str = time.strftime("%A, %d %B %Y", now_t)

        draw_text(
            cr,
            time_str,
            px + 12.0,
            py + 15.0,
            17.0,
            hex_to_rgba(FG_HEX, alpha),
            max_w=pw - 24.0,
            bold=True,
            align_center=True,
        )
        draw_text(
            cr,
            date_str,
            px + 12.0,
            py + 46.0,
            8.0,
            hex_to_rgba(MAGENTA_HEX, alpha),
            max_w=pw - 24.0,
            bold=True,
            align_center=True,
        )

    def _refresh_user_avatar(self):
        found = None
        for cand in AVATAR_PATHS:
            p = os.path.expanduser(cand)
            if os.path.isfile(p):
                found = p
                break
        if found is None:
            for p in sorted(glob.glob(os.path.expanduser("~/.config/polybar/avatar.*"))):
                if os.path.isfile(p):
                    found = p
                    break
        if found is None:
            self.user_avatar_path = None
            self.user_avatar_mtime = 0.0
            self.user_avatar_sm = None
            self.user_avatar_lg = None
            return
        try:
            mtime = os.path.getmtime(found)
            if found == self.user_avatar_path and mtime == self.user_avatar_mtime:
                return
            pb = GdkPixbuf.Pixbuf.new_from_file(found)
            w, h = pb.get_width(), pb.get_height()
            side = min(w, h)
            if w != h:
                pb = pb.new_subpixbuf((w - side) // 2, (h - side) // 2, side, side)
            self.user_avatar_sm = pb.scale_simple(14, 14, GdkPixbuf.InterpType.BILINEAR)
            self.user_avatar_lg = pb.scale_simple(48, 48, GdkPixbuf.InterpType.BILINEAR)
            self.user_avatar_path = found
            self.user_avatar_mtime = mtime
        except Exception:
            self.user_avatar_sm = None
            self.user_avatar_lg = None

    def _read_uptime_str(self):
        try:
            with open("/proc/uptime", "r") as f:
                sec = int(float(f.read().split()[0]))
            hours, rem = divmod(sec // 60, 60)
            days, hours = divmod(hours, 24)
            if days:
                return f"up {days}d {hours}h"
            if hours:
                return f"up {hours}h {rem}m"
            return f"up {rem}m"
        except Exception:
            return "bspwm"

    def _greeting_text(self):
        hour = time.localtime().tm_hour
        if 5 <= hour < 12:
            greet = "Good morning"
        elif 12 <= hour < 17:
            greet = "Good afternoon"
        elif 17 <= hour < 21:
            greet = "Good evening"
        else:
            greet = "Good night"
        return f"{greet}, {self.user_display}"

    def _draw_user_avatar(self, cr, cx, cy, size, pixbuf, alpha):
        r = size / 2.0
        cr.save()
        cr.arc(cx, cy, r, 0.0, 2.0 * math.pi)
        cr.clip()
        if pixbuf is not None:
            Gdk.cairo_set_source_pixbuf(cr, pixbuf, cx - r, cy - r)
            cr.paint_with_alpha(alpha)
        else:
            cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
            cr.paint()
            draw_centered_glyph(cr, "󰀄", cx, cy, max(8.0, size * 0.45), hex_to_rgba(BLUE_HEX, alpha))
        cr.restore()

        cr.save()
        cr.arc(cx, cy, r, 0.0, 2.0 * math.pi)
        cr.set_source_rgba(*hex_to_rgba(BLUE_HEX, 0.7 * alpha))
        cr.set_line_width(1.2 if size > 20 else 0.9)
        cr.stroke()
        cr.restore()

    def _draw_user_collapsed(self, cr, px, py, pw, ph, alpha):
        cy = py + ph / 2.0
        self._draw_user_avatar(cr, px + 16.0, cy, 13.0, self.user_avatar_sm, alpha)
        tw, _ = draw_text(
            cr,
            self.user_name,
            px + 28.0,
            cy,
            7.8,
            hex_to_rgba(FG_HEX, alpha),
            max_w=max(40.0, pw - 46.0),
            bold=True,
            ink_vcenter=True,
        )
        dot_x = min(px + pw - 13.0, px + 28.0 + tw + 8.0)
        cr.save()
        cr.arc(dot_x, cy, 3.0, 0.0, 2.0 * math.pi)
        cr.set_source_rgba(*hex_to_rgba(GREEN_HEX, alpha))
        cr.fill()
        cr.restore()

    def _draw_user_expanded(self, cr, px, py, pw, ph, alpha):
        cy = py + ph / 2.0
        av_size = 48.0
        av_cx = px + 16.0 + av_size / 2.0
        self._draw_user_avatar(cr, av_cx, cy, av_size, self.user_avatar_lg, alpha)

        # Online dot on avatar bottom-right
        dot_x = av_cx + av_size * 0.34
        dot_y = cy + av_size * 0.34
        cr.save()
        cr.arc(dot_x, dot_y, 5.5, 0.0, 2.0 * math.pi)
        cr.set_source_rgba(BG_COLOR[0], BG_COLOR[1], BG_COLOR[2], alpha)
        cr.fill()
        cr.arc(dot_x, dot_y, 3.8, 0.0, 2.0 * math.pi)
        cr.set_source_rgba(*hex_to_rgba(GREEN_HEX, alpha))
        cr.fill()
        cr.restore()

        tx = px + 16.0 + av_size + 14.0
        tw = max(60.0, (px + pw - 14.0) - tx)
        top_y = cy - 22.0
        draw_text(cr, self._greeting_text(), tx, top_y, 8.8, hex_to_rgba(FG_HEX, alpha), max_w=tw, bold=True)
        draw_text(
            cr,
            f"@{self.user_name} • {self.user_host}",
            tx,
            top_y + 16.0,
            7.4,
            hex_to_rgba(BLUE_HEX, alpha),
            max_w=tw,
        )

        ac, cap, bat_status = get_battery_info()
        up = self._read_uptime_str()
        if cap is not None:
            charging = ac == 1 or bat_status in ("Charging", "Full")
            bat_ico = "󰂄" if charging else ("󰂃" if cap <= 15 else "󰁹")
            status_line = f"{bat_ico} {cap}% • {up}"
            status_col = GREEN_HEX if charging else (RED_HEX if cap <= 15 else FG_DIM_HEX)
        else:
            status_line = f"󰥔 {up}"
            status_col = MUTED_HEX
        draw_text(cr, status_line, tx, top_y + 32.0, 7.2, hex_to_rgba(status_col, alpha), max_w=tw)

    def _draw_notifs_collapsed(self, cr, px, py, pw, ph, alpha):
        cy = py + ph / 2.0
        cnt = len(self.notif_history)
        ico_col = BLUE_HEX if cnt > 0 else MUTED_HEX
        draw_centered_glyph(cr, "󰂚", px + 16.0, cy, 8.8, hex_to_rgba(ico_col, alpha))
        label = f"Notifs ({cnt})" if cnt > 0 else "No Notifs"
        txt_col = FG_HEX if cnt > 0 else MUTED_HEX
        draw_text(
            cr,
            label,
            px + 28.0,
            cy,
            7.6,
            hex_to_rgba(txt_col, alpha),
            max_w=max(40.0, pw - 38.0),
            bold=(cnt > 0),
            ink_vcenter=True,
        )

    def _draw_notifs_expanded(self, cr, px, py, pw, ph, alpha):
        pad_x = 14.0
        top_y = py + 12.0
        cnt = len(self.notif_history)

        draw_text(
            cr,
            f"Notifications ({cnt})" if cnt else "Notifications",
            px + pad_x,
            top_y,
            8.2,
            hex_to_rgba(FG_HEX, alpha),
            bold=True,
        )

        self.hit_notifs_clear = None
        if cnt > 0:
            clr_w = 42.0
            clr_h = 16.0
            clr_x = px + pw - pad_x - clr_w
            clr_y = top_y - 1.0
            self.hit_notifs_clear = (clr_x, clr_y, clr_x + clr_w, clr_y + clr_h)
            hov = self.hover_btn == "notifs_clear"
            rounded_rect_path(cr, clr_x, clr_y, clr_w, clr_h, 5.5)
            cr.set_source_rgba(*hex_to_rgba(RED_HEX, alpha * (0.28 if hov else 0.14)))
            cr.fill()
            draw_text(
                cr,
                "Clear",
                clr_x + 4.0,
                clr_y + clr_h / 2.0,
                6.8,
                hex_to_rgba(RED_HEX, alpha),
                max_w=clr_w - 8.0,
                bold=True,
                align_center=True,
                ink_vcenter=True,
            )

        if cnt == 0:
            draw_text(
                cr,
                "No recent notifications",
                px + pad_x,
                py + ph / 2.0 + 6.0,
                7.8,
                hex_to_rgba(MUTED_HEX, alpha),
                max_w=pw - 2.0 * pad_x,
                align_center=True,
                vcenter=True,
            )
            return

        row_y = top_y + 22.0
        row_h = 26.0
        gap = 4.0
        for item in self.notif_history[:3]:
            rounded_rect_path(cr, px + pad_x, row_y, pw - 2.0 * pad_x, row_h, 7.0)
            cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha * 0.85))
            cr.fill()

            cy = row_y + row_h / 2.0
            draw_centered_glyph(cr, item["icon"], px + pad_x + 12.0, cy, 8.5, hex_to_rgba(item["accent"], alpha))

            ts_w, _ = measure_text(cr, item["time"], 6.6)
            ts_x = px + pw - pad_x - 8.0 - ts_w
            draw_text(cr, item["time"], ts_x, cy, 6.6, hex_to_rgba(MUTED_HEX, alpha), ink_vcenter=True)

            msg = item["summary"] or item["body"]
            title_txt = f"{item['app']}: {msg}" if item["app"] and msg else (msg or item["app"])
            tx = px + pad_x + 24.0
            tw = max(40.0, ts_x - tx - 8.0)
            draw_text(cr, title_txt, tx, cy, 7.3, hex_to_rgba(FG_HEX, alpha), max_w=tw, ink_vcenter=True)
            row_y += row_h + gap

    def _draw_collapsed_media(self, cr, px, py, pw, ph, alpha):
        player = self.active_player
        is_playing = player.get("status") == "Playing"
        _, accent_hex = detect_source(player)

        bar_color = hex_to_rgba(accent_hex if is_playing else MUTED_HEX, alpha)
        bars_w = self._draw_cava_bars(cr, px + 12, py + ph / 2.0, 10.0, bar_color, bar_w=2.2, gap=1.8)

        title = clean_title(player)
        artist = player.get("artist", "")
        lyric = get_current_lyric(self.lyrics_lines, self.effective_position_sec(), self.lyrics_timestamps) if is_playing else ""
        if lyric:
            text = lyric
        else:
            text = f"{title} - {artist}" if artist and artist.lower() not in title.lower() else title
        text_color = hex_to_rgba(FG_HEX if is_playing else MUTED_HEX, alpha)
        text_x = px + 12 + bars_w + 8
        draw_text(cr, text, text_x, py + ph / 2.0, 7.5, text_color, max_w=(px + pw - 10) - text_x, vcenter=True)

    def _draw_expanded_media(self, cr, px, py, pw, ph, alpha):
        player = self.active_player
        is_playing = player.get("status") == "Playing"
        _, accent_hex = detect_source(player)
        accent_rgba = hex_to_rgba(accent_hex, alpha)

        pad_x = 14.0
        art_x = px + pad_x
        art_y = py + 10.0
        art_size = 58.0

        # Album art or fallback rounded box
        cr.save()
        rounded_rect_path(cr, art_x, art_y, art_size, art_size, 10.0)
        cr.clip()
        if self.art_pixbuf is not None:
            Gdk.cairo_set_source_pixbuf(cr, self.art_pixbuf, art_x, art_y)
            cr.paint_with_alpha(alpha)
        else:
            cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
            cr.paint()
            draw_centered_glyph(cr, "", art_x + art_size / 2.0, art_y + art_size / 2.0, 16, accent_rgba)
        cr.restore()

        # Cava bars at top-right
        cava_w = 5 * 2.4 + 4 * 2.2
        cava_x = px + pw - pad_x - cava_w
        cava_color = hex_to_rgba(accent_hex if is_playing else MUTED_HEX, alpha)
        self._draw_cava_bars(cr, cava_x, art_y + 10.0, 14.0, cava_color, bar_w=2.4, gap=2.2)

        # Title & artist
        info_x = art_x + art_size + 12.0
        info_max_w = max(60.0, cava_x - info_x - 8.0)
        title = re.sub(r"\s+", " ", clean_title(player)).strip()
        artist = re.sub(r"\s+", " ", player.get("artist", "") or player.get("name", "")).strip()
        draw_text(cr, title, info_x, art_y, 8.0, hex_to_rgba(FG_HEX, alpha), max_w=info_max_w, bold=True)
        draw_text(cr, artist, info_x, art_y + 15.0, 7.5, hex_to_rgba(FG_DIM_HEX, alpha), max_w=info_max_w)

        # Control buttons (Prev, Play/Pause, Next)
        ctrl_y = art_y + 47.0
        ctrl_center_x = info_x + (px + pw - pad_x - info_x) / 2.0
        prev_cx = ctrl_center_x - 34.0
        toggle_cx = ctrl_center_x
        next_cx = ctrl_center_x + 34.0

        self.hit_prev = (prev_cx - 12, ctrl_y - 12, prev_cx + 12, ctrl_y + 12)
        self.hit_toggle = (toggle_cx - 12, ctrl_y - 12, toggle_cx + 12, ctrl_y + 12)
        self.hit_next = (next_cx - 12, ctrl_y - 12, next_cx + 12, ctrl_y + 12)

        # Hover highlight circles for Prev / Next
        for btn_name, btn_cx in (("prev", prev_cx), ("next", next_cx)):
            if self.hover_btn == btn_name:
                cr.save()
                cr.arc(btn_cx, ctrl_y, 10.5, 0.0, 2.0 * math.pi)
                cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
                cr.fill()
                cr.restore()

        # Play/Pause circular accent pill
        cr.save()
        cr.arc(toggle_cx, ctrl_y, 11.0, 0.0, 2.0 * math.pi)
        fill_alpha = alpha if self.hover_btn == "toggle" else alpha * 0.9
        cr.set_source_rgba(*hex_to_rgba(accent_hex, fill_alpha))
        cr.fill()
        cr.restore()

        prev_col = hex_to_rgba(FG_HEX if self.hover_btn == "prev" else FG_DIM_HEX, alpha)
        next_col = hex_to_rgba(FG_HEX if self.hover_btn == "next" else FG_DIM_HEX, alpha)
        _draw_media_icon(cr, "prev", prev_cx, ctrl_y, 9.5, prev_col)
        _draw_media_icon(cr, "pause" if is_playing else "play", toggle_cx, ctrl_y, 10.0, (BG_COLOR[0], BG_COLOR[1], BG_COLOR[2], alpha))
        _draw_media_icon(cr, "next", next_cx, ctrl_y, 9.5, next_col)

        # Optional synced lyric line between album art and seek bar
        if self.lyrics_lines and ph >= 106.0:
            lyric = get_current_lyric(self.lyrics_lines, self.effective_position_sec(), self.lyrics_timestamps)
            lyric_cy = art_y + art_size + 14.0
            lyric_text = lyric if lyric else "♪"
            lyric_color = hex_to_rgba(FG_HEX if lyric else MUTED_HEX, alpha)
            draw_text(
                cr,
                lyric_text,
                art_x,
                lyric_cy,
                7.5,
                lyric_color,
                max_w=pw - 2.0 * pad_x,
                align_center=True,
                vcenter=True,
            )

        # Bottom seek bar + timestamps
        pos = int(self.effective_position_sec() * 1_000_000)
        length = player.get("length", 0)
        row_cy = py + ph - 14.0
        pos_str = format_time(pos)
        len_str = format_time(length) if length > 0 else "--:--"

        pos_w, _ = draw_text(cr, pos_str, art_x, row_cy, 7.0, hex_to_rgba(FG_DIM_HEX, alpha), vcenter=True)
        len_w, _ = measure_text(cr, len_str, 7.0)
        len_x = px + pw - pad_x - len_w
        draw_text(cr, len_str, len_x, row_cy, 7.0, hex_to_rgba(MUTED_HEX, alpha), vcenter=True)

        bar_x = art_x + pos_w + 8.0
        bar_w = max(40.0, len_x - bar_x - 8.0)
        bar_h = 5.0 if self.hover_btn == "seek" else 4.0
        bar_y = row_cy - bar_h / 2.0
        self.hit_seek = (bar_x, row_cy - 8.0, bar_x + bar_w, row_cy + 8.0)

        rounded_rect_path(cr, bar_x, bar_y, bar_w, bar_h, bar_h / 2.0)
        cr.set_source_rgba(*hex_to_rgba(PILL_BG_HEX, alpha))
        cr.fill()

        if length > 0:
            ratio = max(0.0, min(1.0, pos / length))
            fill_w = max(4.0, bar_w * ratio)
            rounded_rect_path(cr, bar_x, bar_y, fill_w, bar_h, bar_h / 2.0)
            cr.set_source_rgba(*accent_rgba)
            cr.fill()

    # -----------------------------------------------------------------------
    # Background Watchers & Main-Thread Callbacks
    # -----------------------------------------------------------------------

    def start_watchers(self):
        threading.Thread(target=self._watch_playerctl, daemon=True).start()
        threading.Thread(target=self._watch_cava, daemon=True).start()
        threading.Thread(target=self._watch_pulseaudio, daemon=True).start()
        threading.Thread(target=self._watch_brightness, daemon=True).start()
        if not self._bt_dbus_active:
            threading.Thread(target=self._watch_bluetooth, daemon=True).start()
        threading.Thread(target=self._watch_battery, daemon=True).start()
        threading.Thread(target=self._watch_usb, daemon=True).start()
        threading.Thread(target=self._watch_fullscreen, daemon=True).start()

    def _on_players_update(self, players):
        prev_active = self.active_player
        was_none = prev_active is None
        self.players = players
        self.active_player = pick_active_player(players)
        self.pos_sync_time = time.time()
        if was_none and self.active_player is not None:
            self.page = "media"
        elif not was_none and self.active_player is None and self.page == "media":
            self.page = "clock"
        if self.active_player:
            art_url = self.active_player.get("art_url", "")
            if art_url != self.art_url_loaded and art_url != self.art_loading_url:
                self.art_loading_url = art_url
                if not art_url:
                    self.art_url_loaded = ""
                    self.art_pixbuf = None
                else:
                    threading.Thread(
                        target=self._load_art_async, args=(art_url,), daemon=True
                    ).start()

            title = self.active_player.get("title", "")
            artist = self.active_player.get("artist", "")
            duration_sec = self.active_player.get("length", 0) / 1_000_000.0
            lkey = f"{title}|{artist}"
            if lkey != self.lyrics_key and lkey != self.lyrics_loading_key:
                self.lyrics_loading_key = lkey
                self.lyrics_lines = []
                self.lyrics_timestamps = []
                if title:
                    threading.Thread(
                        target=self._load_lyrics_async,
                        args=(lkey, title, artist, duration_sec),
                        daemon=True,
                    ).start()
                else:
                    self.lyrics_key = lkey
        else:
            self.art_url_loaded = ""
            self.art_loading_url = ""
            self.art_pixbuf = None
            self.lyrics_key = ""
            self.lyrics_loading_key = ""
            self.lyrics_lines = []
            self.lyrics_timestamps = []

        self._sync_lyric_timer()

        # Avoid unnecessary _raise_window() + full redraw when already visible and
        # only background metadata/position ticked in collapsed non-lyric mode.
        cur = self.active_player
        same_identity = (
            prev_active is not None
            and cur is not None
            and prev_active.get("name") == cur.get("name")
            and prev_active.get("status") == cur.get("status")
            and prev_active.get("title") == cur.get("title")
            and prev_active.get("artist") == cur.get("artist")
            and prev_active.get("length") == cur.get("length")
        ) or (prev_active is None and cur is None)

        if not same_identity or not self.get_visible():
            self.recompute_target(raise_win=not same_identity)
        elif self.hovered or self.lyrics_lines:
            self.drawing_area.queue_draw()
        return False

    def _sync_lyric_timer(self):
        """Run a lightweight 300ms redraw timer only while Playing with synced lyrics."""
        want_timer = bool(
            self.active_player
            and self.active_player.get("status") == "Playing"
            and self.lyrics_lines
        )
        if want_timer and self.lyric_timer_id is None:
            self.lyric_timer_id = GLib.timeout_add(300, self._on_lyric_tick)
        elif not want_timer and self.lyric_timer_id is not None:
            GLib.source_remove(self.lyric_timer_id)
            self.lyric_timer_id = None

    def _on_lyric_tick(self):
        if not (
            self.active_player
            and self.active_player.get("status") == "Playing"
            and self.lyrics_lines
        ):
            self.lyric_timer_id = None
            return False
        if self.get_visible() and not self.has_active_hud() and not self.has_active_notif():
            self.drawing_area.queue_draw()
        return True

    def _load_lyrics_async(self, lkey, title, artist, duration_sec):
        lines = fetch_synced_lyrics(title, artist, duration_sec)
        timestamps = [item[0] for item in lines] if lines else []

        def apply_lyrics():
            if self.lyrics_loading_key == lkey:
                self.lyrics_key = lkey
                self.lyrics_lines = lines
                self.lyrics_timestamps = timestamps
                self._sync_lyric_timer()
                self.recompute_target(raise_win=False)
            return False

        GLib.idle_add(apply_lyrics)

    def _load_art_async(self, art_url):
        pixbuf = None
        try:
            local_path = None
            if art_url.startswith("file://"):
                local_path = urllib.parse.unquote(urllib.parse.urlparse(art_url).path)
            elif art_url.startswith("http://") or art_url.startswith("https://"):
                os.makedirs(ART_CACHE_DIR, exist_ok=True)
                digest = hashlib.sha1(art_url.encode("utf-8")).hexdigest()
                cached = os.path.join(ART_CACHE_DIR, f"{digest}.img")
                if not os.path.exists(cached):
                    req = urllib.request.Request(art_url, headers={"User-Agent": "DynamicIsland/1.0"})
                    with urllib.request.urlopen(req, timeout=3.0) as resp:
                        data = resp.read(2 * 1024 * 1024)
                    with open(cached, "wb") as f:
                        f.write(data)
                local_path = cached
            elif os.path.exists(art_url):
                local_path = art_url

            if local_path and os.path.exists(local_path):
                pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(local_path, 58, 58, False)
        except Exception:
            pixbuf = None

        def apply_art():
            if self.art_loading_url == art_url:
                self.art_url_loaded = art_url
                self.art_pixbuf = pixbuf
                self.drawing_area.queue_draw()
            return False

        GLib.idle_add(apply_art)

    def _on_hud_event(self, icon, accent, label, pct, duration, pct_label=None):
        self.hud = {
            "icon": icon,
            "accent": accent,
            "label": label,
            "pct": pct,
            "pct_label": pct_label,
        }
        self.hud_until = time.time() + duration
        if self.hud_timer_id is not None:
            GLib.source_remove(self.hud_timer_id)
        self.hud_timer_id = GLib.timeout_add(int(duration * 1000) + 50, self._on_hud_expire)
        self.recompute_target()
        return False

    def _on_hud_expire(self):
        self.hud_timer_id = None
        if not self.has_active_hud():
            self.hud = None
            self.recompute_target()
        return False

    def _start_dbus_monitor(self):
        """Subscribe to org.freedesktop.Notifications.Notify calls over session D-Bus."""
        if not DBUS_AVAILABLE:
            return
        try:
            bus = dbus.SessionBus(private=True)
            match = "type='method_call',interface='org.freedesktop.Notifications',member='Notify'"
            try:
                mon = bus.get_object("org.freedesktop.DBus", "/org/freedesktop/DBus")
                iface = dbus.Interface(mon, "org.freedesktop.DBus.Monitoring")
                iface.BecomeMonitor([match], dbus.UInt32(0))
            except Exception:
                bus.add_match_string_non_blocking(f"eavesdrop='true',{match}")
            bus.add_message_filter(self._on_dbus_message)
            self._mon_bus = bus
        except Exception:
            self._mon_bus = None

    def _on_dbus_message(self, _bus, msg):
        try:
            if (
                msg.get_interface() != "org.freedesktop.Notifications"
                or msg.get_member() != "Notify"
            ):
                return
            args = msg.get_args_list()
            if len(args) < 7:
                return
            app_name = strip_markup(str(args[0]))
            app_icon = str(args[2]).strip()
            summary = strip_markup(str(args[3]))
            body = strip_markup(str(args[4]))
            hints = args[6] if isinstance(args[6], dict) else {}
            urgency = int(hints.get("urgency", 1))
            if not summary and not body:
                return
            threading.Thread(
                target=self._prepare_notification,
                args=(app_name, app_icon, summary, body, urgency),
                daemon=True,
            ).start()
        except Exception:
            pass

    def _prepare_notification(self, app_name, app_icon, summary, body, urgency):
        dnd = is_dnd_paused()
        pixbuf = None
        if not dnd and app_icon:
            try:
                local_path = None
                if app_icon.startswith("file://"):
                    local_path = urllib.parse.unquote(urllib.parse.urlparse(app_icon).path)
                elif os.path.exists(app_icon):
                    local_path = app_icon
                if local_path and os.path.exists(local_path):
                    pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(local_path, 40, 40, False)
            except Exception:
                pixbuf = None

        icon, accent = notif_style(app_name, urgency)
        notif = {
            "app": app_name,
            "app_icon": app_icon,
            "summary": summary,
            "body": body,
            "urgency": urgency,
            "dnd": dnd,
            "icon": icon,
            "accent": accent,
            "pixbuf": pixbuf,
        }
        GLib.idle_add(self._on_notification, notif)

    def _on_notification(self, notif):
        if notif.get("pixbuf") is None and not notif.get("dnd"):
            app_icon = notif.get("app_icon", "")
            if app_icon and "/" not in app_icon:
                try:
                    theme = Gtk.IconTheme.get_default()
                    if theme is not None:
                        notif["pixbuf"] = theme.load_icon(app_icon, 40, 0)
                except Exception:
                    pass

        if notif.get("dnd"):
            dur = NOTIF_DND_DURATION
        elif notif.get("urgency") == 2:
            dur = NOTIF_CRIT_DURATION
        else:
            dur = NOTIF_DURATION

        self.notif = notif
        self.notif_hovered = False
        self.notif_duration = dur
        self.notif_until = time.time() + dur

        self.notif_history.insert(0, {
            "time": time.strftime("%H:%M"),
            "app": notif.get("app", ""),
            "summary": notif.get("summary", ""),
            "body": notif.get("body", ""),
            "icon": notif.get("icon", "󰂚"),
            "accent": notif.get("accent", BLUE_HEX),
        })
        if len(self.notif_history) > 5:
            del self.notif_history[5:]

        if not self.get_visible():
            if notif.get("dnd"):
                self.cur_w, self.cur_h, self.cur_r = 160.0, 18.0, 8.0
            else:
                self.cur_w, self.cur_h, self.cur_r = COLLAPSED_W, COLLAPSED_H, COLLAPSED_R
            self.expand_t = 0.0

        if self.notif_timer_id is not None:
            GLib.source_remove(self.notif_timer_id)
        self.notif_timer_id = GLib.timeout_add(int(dur * 1000) + 60, self._on_notif_expire)
        self.recompute_target()
        return False

    def _on_notif_expire(self):
        self.notif_timer_id = None
        if not self.has_active_notif():
            self.notif = None
            self.notif_hovered = False
            self.recompute_target()
        return False

    def _start_bt_dbus_monitor(self):
        """Subscribe to BlueZ Device1.Connected changes over system D-Bus (zero polling)."""
        if not DBUS_AVAILABLE:
            return False
        try:
            sys_bus = dbus.SystemBus()

            def on_props_changed(interface, changed, _invalidated, path=None):
                if interface != "org.bluez.Device1":
                    return
                if "Connected" in changed and bool(changed["Connected"]):
                    dev_name = "Bluetooth Device"
                    try:
                        obj = sys_bus.get_object("org.bluez", path)
                        props = dbus.Interface(obj, "org.freedesktop.DBus.Properties")
                        dev_name = str(props.Get("org.bluez.Device1", "Alias"))
                    except Exception:
                        pass
                    self._on_hud_event("󰂯", CYAN_HEX, f"Connected: {dev_name}", None, BT_HUD_DURATION)

            sys_bus.add_signal_receiver(
                on_props_changed,
                signal_name="PropertiesChanged",
                dbus_interface="org.freedesktop.DBus.Properties",
                path_keyword="path",
            )
            self._sys_bt_bus = sys_bus
            return True
        except Exception:
            return False

    def _on_cava_frame(self, values):
        self.cava_targets = values
        if self.get_visible() and self.cava_want and not self.has_active_hud():
            self._ensure_anim(33)
        return False

    def _flush_cava_frame(self):
        with self._cava_lock:
            values = self._pending_cava_values
            self._cava_idle_pending = False
        if values is not None:
            self._on_cava_frame(values)
        return False

    def _queue_cava_frame(self, values):
        with self._cava_lock:
            self._pending_cava_values = values
            if not self._cava_idle_pending:
                self._cava_idle_pending = True
                GLib.idle_add(self._flush_cava_frame)

    def _on_fullscreen_change(self, is_fs):
        if is_fs != self.fullscreen:
            self.fullscreen = is_fs
            self.recompute_target()
        return False

    def _watch_playerctl(self):
        def players_signature(players):
            return tuple(
                (
                    p.get("name"),
                    p.get("status"),
                    p.get("title"),
                    p.get("artist"),
                    p.get("url"),
                    p.get("art_url"),
                    p.get("length"),
                )
                for p in players
            )

        def poll_loop():
            last_sig = None
            last_pos_sync = 0.0
            while True:
                players = get_players_metadata()
                sig = players_signature(players)
                has_playing = any(p.get("status") == "Playing" for p in players)
                now = time.monotonic()
                if sig != last_sig or (has_playing and now - last_pos_sync >= 4.0):
                    last_sig = sig
                    last_pos_sync = now
                    GLib.idle_add(self._on_players_update, players)
                time.sleep(2.5 if has_playing else 5.0)

        threading.Thread(target=poll_loop, daemon=True).start()

        while True:
            try:
                proc = subprocess.Popen(
                    ["playerctl", "-a", "metadata", "--follow", "--format", "{{status}}{{xesam:title}}"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                )
                if proc.stdout:
                    for _ in proc.stdout:
                        players = get_players_metadata()
                        GLib.idle_add(self._on_players_update, players)
                proc.wait()
            except Exception:
                pass
            time.sleep(2.0)

    def _watch_cava(self):
        proc = None
        while True:
            if not self.cava_want:
                if proc is not None:
                    try:
                        proc.terminate()
                        proc.wait(timeout=1.0)
                    except Exception:
                        try:
                            proc.kill()
                        except Exception:
                            pass
                    proc = None
                    self._queue_cava_frame([0.12] * CAVA_BAR_COUNT)
                self._cava_event.wait(timeout=1.0)
                self._cava_event.clear()
                continue

            try:
                ensure_cava_config()
                proc = subprocess.Popen(
                    ["cava", "-p", CAVA_CONF_PATH],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                    bufsize=1,
                )
                if proc.stdout:
                    for line in proc.stdout:
                        if not self.cava_want:
                            break
                        vals = [v for v in line.strip().split(";") if v.isdigit()]
                        if len(vals) >= CAVA_BAR_COUNT:
                            norm = [
                                max(0.12, min(1.0, int(v) / 100.0))
                                for v in vals[:CAVA_BAR_COUNT]
                            ]
                            self._queue_cava_frame(norm)
            except Exception:
                time.sleep(1.0)
            finally:
                if proc is not None:
                    try:
                        proc.terminate()
                        proc.wait(timeout=1.0)
                    except Exception:
                        try:
                            proc.kill()
                        except Exception:
                            pass
                    proc = None

    def _watch_pulseaudio(self):
        last_vol, last_muted = get_volume_state()
        last_mic_muted = get_mic_muted()
        last_port = get_sink_port()
        while True:
            try:
                proc = subprocess.Popen(
                    ["pactl", "subscribe"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                )
                if proc.stdout:
                    for line in proc.stdout:
                        low = line.lower()
                        is_sink = "on sink " in low
                        is_card = "on card " in low
                        if is_sink or is_card:
                            port = get_sink_port()
                            if port is not None and port != last_port:
                                last_port = port
                                vol_now, muted_now = get_volume_state()
                                if vol_now is not None:
                                    last_vol, last_muted = vol_now, muted_now
                                if "headphone" in port or "headset" in port:
                                    GLib.idle_add(self._on_hud_event, "󰋋", CYAN_HEX, "Headphones Connected", None, HUD_DURATION)
                                elif "speaker" in port:
                                    GLib.idle_add(self._on_hud_event, "󰓃", MAGENTA_HEX, "Speakers Active", None, HUD_DURATION)
                                elif "hdmi" in port:
                                    GLib.idle_add(self._on_hud_event, "󰡁", BLUE_HEX, "HDMI Audio", None, HUD_DURATION)
                                continue
                        if is_sink:
                            vol, muted = get_volume_state()
                            if vol is not None and (vol != last_vol or muted != last_muted):
                                last_vol, last_muted = vol, muted
                                if muted:
                                    GLib.idle_add(self._on_hud_event, "", RED_HEX, "Muted", None, HUD_DURATION)
                                else:
                                    icon = "" if vol < 33 else ("" if vol < 66 else "")
                                    GLib.idle_add(self._on_hud_event, icon, MAGENTA_HEX, f"{vol}%", vol, HUD_DURATION)
                        elif "on source " in low:
                            mic_muted = get_mic_muted()
                            if mic_muted is not None and mic_muted != last_mic_muted:
                                last_mic_muted = mic_muted
                                if mic_muted:
                                    GLib.idle_add(self._on_hud_event, "󰍭", RED_HEX, "Mic Muted", None, HUD_DURATION)
                                else:
                                    GLib.idle_add(self._on_hud_event, "󰍬", GREEN_HEX, "Mic Active", None, HUD_DURATION)
                proc.wait()
            except Exception:
                pass
            time.sleep(3.0)

    def _watch_brightness(self):
        last_val = get_brightness_percent()
        while True:
            time.sleep(0.40)
            cur = get_brightness_percent()
            if cur is not None and cur != last_val:
                last_val = cur
                icon = "󰃞" if cur < 35 else ("󰃟" if cur < 70 else "󰃠")
                GLib.idle_add(self._on_hud_event, icon, YELLOW_HEX, f"{cur}%", cur, HUD_DURATION)

    def _watch_bluetooth(self):
        last_bt = get_connected_bt()
        while True:
            time.sleep(5.0)
            cur_bt = get_connected_bt()
            newly = cur_bt - last_bt
            last_bt = cur_bt
            if newly:
                dev = sorted(newly)[0]
                GLib.idle_add(self._on_hud_event, "󰂯", CYAN_HEX, f"Connected: {dev}", None, BT_HUD_DURATION)

    def _watch_battery(self):
        last_ac, last_cap, last_status = get_battery_info()
        low_alerted = bool(last_cap is not None and last_cap <= 15 and last_status == "Discharging")
        full_alerted = bool(
            last_cap is not None
            and (last_cap >= 100 or last_status == "Full")
            and (last_ac == 1 or last_status in ("Charging", "Full"))
        )
        while True:
            time.sleep(5.0)
            ac, cap, status = get_battery_info()
            if cap is None:
                continue

            plugged = (last_ac == 0 and ac == 1) or (
                last_status == "Discharging" and status in ("Charging", "Full")
            )
            unplugged = (last_ac == 1 and ac == 0) or (
                last_status in ("Charging", "Full") and status == "Discharging"
            )

            if plugged:
                low_alerted = False
                GLib.idle_add(
                    self._on_hud_event,
                    "󰂄",
                    GREEN_HEX,
                    f"Charging {cap}%",
                    cap,
                    3.0,
                    f"{cap}%",
                )
            elif unplugged:
                full_alerted = False
                GLib.idle_add(
                    self._on_hud_event,
                    "󰁾",
                    YELLOW_HEX,
                    f"Battery {cap}%",
                    cap,
                    2.5,
                    f"{cap}%",
                )
            elif status == "Discharging" and cap <= 15 and not low_alerted:
                low_alerted = True
                GLib.idle_add(
                    self._on_hud_event,
                    "󰂃",
                    RED_HEX,
                    f"Low {cap}%",
                    cap,
                    4.0,
                    f"Low {cap}%",
                )
            elif (ac == 1 or status in ("Charging", "Full")) and (cap >= 100 or status == "Full") and not full_alerted:
                full_alerted = True
                GLib.idle_add(
                    self._on_hud_event,
                    "󰁹",
                    GREEN_HEX,
                    "Battery Full",
                    100,
                    4.0,
                    "Full",
                )
            elif cap > 20 or ac == 1:
                low_alerted = False
                if cap < 98:
                    full_alerted = False

            last_ac, last_cap, last_status = ac, cap, status

    def _on_usb_event(self, disk_dev, part_dev, label, mountpoint):
        self.usb_hud = {
            "disk": disk_dev,
            "part": part_dev,
            "label": label,
            "mountpoint": mountpoint,
        }
        self.usb_hovered = False
        self.usb_until = time.time() + USB_HUD_DURATION
        if self.usb_timer_id is not None:
            GLib.source_remove(self.usb_timer_id)
        self.usb_timer_id = GLib.timeout_add(int(USB_HUD_DURATION * 1000) + 50, self._on_usb_expire)
        self.recompute_target()
        return False

    def _on_usb_expire(self):
        self.usb_timer_id = None
        if not self.has_active_usb():
            self.usb_hud = None
            self.usb_hovered = False
            self.recompute_target()
        return False

    def _usb_open_action(self, usb):
        def worker():
            mp = usb.get("mountpoint")
            part = usb.get("part") or usb.get("disk")
            if not mp and part:
                subprocess.run(["gio", "mount", "-d", f"/dev/{part}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                try:
                    res = subprocess.run(
                        ["lsblk", "-no", "MOUNTPOINT", f"/dev/{part}"],
                        capture_output=True,
                        text=True,
                        timeout=1.5,
                    )
                    mp = res.stdout.strip().splitlines()[0].strip() if res.stdout.strip() else ""
                except Exception:
                    mp = ""
            if mp:
                subprocess.Popen(["thunar", mp], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            else:
                subprocess.Popen(["thunar"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        threading.Thread(target=worker, daemon=True).start()

    def _usb_eject_action(self, usb):
        def worker():
            mp = usb.get("mountpoint")
            part = usb.get("part")
            disk = usb.get("disk")
            label = usb.get("label", "USB")
            ok = False
            if mp:
                r = subprocess.run(["gio", "mount", "-u", mp], capture_output=True)
                ok = r.returncode == 0
                if not ok:
                    r2 = subprocess.run(["umount", mp], capture_output=True)
                    ok = r2.returncode == 0
            if disk:
                r3 = subprocess.run(["eject", f"/dev/{disk}"], capture_output=True)
                ok = ok or (r3.returncode == 0)
            elif part and not mp:
                ok = True
            if ok:
                GLib.idle_add(self._on_hud_event, "󰕓", GREEN_HEX, f"Ejected {label}", None, HUD_DURATION)
            else:
                GLib.idle_add(self._on_hud_event, "󰀨", RED_HEX, f"Busy: {label}", None, HUD_DURATION)

        threading.Thread(target=worker, daemon=True).start()

    def _watch_usb(self):
        def list_usb_disks():
            found = set()
            try:
                for dev in os.listdir("/sys/block"):
                    if not (dev.startswith("sd") or dev.startswith("mmcblk")):
                        continue
                    rem_path = f"/sys/block/{dev}/removable"
                    try:
                        with open(rem_path, "r") as f:
                            if f.read().strip() == "1":
                                found.add(dev)
                                continue
                    except OSError:
                        pass
                    try:
                        if "usb" in os.path.realpath(f"/sys/block/{dev}").lower():
                            found.add(dev)
                    except OSError:
                        pass
            except OSError:
                pass
            return found

        known = list_usb_disks()
        while True:
            time.sleep(3.0)
            current = list_usb_disks()
            added = sorted(current - known)
            known = current
            for disk in added:
                time.sleep(1.2)
                part = disk
                label = disk.upper()
                mountpoint = ""
                try:
                    res = subprocess.run(
                        ["lsblk", "-J", "-o", "NAME,LABEL,MOUNTPOINT,TYPE", f"/dev/{disk}"],
                        capture_output=True,
                        text=True,
                        timeout=2.0,
                    )
                    if res.returncode == 0 and res.stdout.strip():
                        data = json.loads(res.stdout)
                        nodes = data.get("blockdevices", [])
                        candidates = []
                        for node in nodes:
                            children = node.get("children") or []
                            candidates.extend(children if children else [node])
                        if candidates:
                            picked = next((c for c in candidates if c.get("mountpoint")), candidates[0])
                            part = picked.get("name") or disk
                            label = picked.get("label") or picked.get("name") or disk.upper()
                            mountpoint = picked.get("mountpoint") or ""
                except Exception:
                    pass
                GLib.idle_add(self._on_usb_event, disk, part, label, mountpoint)

    def _watch_fullscreen(self):
        def query_fs():
            try:
                res = subprocess.run(
                    ["bspc", "query", "-N", "-n", "focused.fullscreen"],
                    capture_output=True,
                    text=True,
                    timeout=0.5,
                )
                return bool(res.stdout.strip())
            except Exception:
                return False

        last_fs = query_fs()
        GLib.idle_add(self._on_fullscreen_change, last_fs)

        while True:
            try:
                proc = subprocess.Popen(
                    ["bspc", "subscribe", "node_state", "node_focus", "desktop_focus"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                    bufsize=1,
                )
                if proc.stdout:
                    for _ in proc.stdout:
                        is_fs = query_fs()
                        if is_fs != last_fs:
                            last_fs = is_fs
                            GLib.idle_add(self._on_fullscreen_change, is_fs)
                proc.wait()
            except Exception:
                pass
            time.sleep(2.0)


def send_signal_to_instance(sig):
    """Send a signal to the running dynamic_island_gtk.py instance."""
    if not os.path.exists(PID_FILE):
        return False
    try:
        with open(PID_FILE, "r") as f:
            pid = int(f.read().strip())
        os.kill(pid, sig)
        return True
    except Exception:
        return False


def main():
    if "--toggle-clock" in sys.argv[1:]:
        send_signal_to_instance(signal.SIGUSR1)
        return
    if "--toggle-controls" in sys.argv[1:]:
        send_signal_to_instance(signal.SIGUSR2)
        return
    if DBUS_AVAILABLE:
        DBusGMainLoop(set_as_default=True)
    acquire_single_instance()
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    signal.signal(signal.SIGTERM, signal.SIG_DFL)
    DynamicIslandWindow()
    Gtk.main()


if __name__ == "__main__":
    main()
