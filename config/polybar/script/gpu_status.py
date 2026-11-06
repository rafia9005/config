#!/usr/bin/env python3
"""Polybar Dual-GPU (iGPU + dGPU) monitor module for modules-right."""

import glob
import os
import re
import subprocess
import sys

FG = "#a9b1d6"
FG_BRIGHT = "#c0caf5"
MUTED = "#565f89"
CYAN = "#7dcfff"
MAGENTA = "#bb9af7"
YELLOW = "#e0af68"
RED = "#f7768e"

MODE_FILE = "/tmp/polybar-gpu-mode"


def read_int(path):
    """Read an integer from sysfs path, or return None on error."""
    try:
        with open(path, "r") as f:
            return int(f.read().strip())
    except Exception:
        return None


def read_str(path):
    """Read stripped string from sysfs path, or return '' on error."""
    try:
        with open(path, "r") as f:
            return f.read().strip()
    except Exception:
        return ""


def get_mode():
    """Return current display mode ('usage' or 'vram')."""
    return "vram" if read_str(MODE_FILE) == "vram" else "usage"


def toggle_mode():
    """Toggle between 'usage' and 'vram' display modes."""
    next_mode = "vram" if get_mode() == "usage" else "usage"
    try:
        with open(MODE_FILE, "w") as f:
            f.write(next_mode)
    except OSError:
        pass


def read_gpu_metrics(device_dir):
    """Read metrics from a DRM device directory without waking suspended GPUs."""
    status = read_str(os.path.join(device_dir, "power", "runtime_status"))
    if status == "suspended":
        return {"suspended": True}

    temp = None
    for hw in sorted(glob.glob(os.path.join(device_dir, "hwmon", "hwmon*"))):
        val = read_int(os.path.join(hw, "temp1_input"))
        if val is not None and 0 < val < 150000:
            temp = val // 1000
            break

    return {
        "suspended": False,
        "temp": temp,
        "busy": read_int(os.path.join(device_dir, "gpu_busy_percent")),
        "vram_used": read_int(os.path.join(device_dir, "mem_info_vram_used")),
        "vram_total": read_int(os.path.join(device_dir, "mem_info_vram_total")),
    }


def get_gpus():
    """Return (igpu_dict, dgpu_dict) by inspecting /sys/class/drm/card*."""
    cards = []
    for cpath in sorted(glob.glob("/sys/class/drm/card*")):
        cname = os.path.basename(cpath)
        if not re.match(r"^card\d+$", cname):
            continue
        dev_dir = os.path.join(cpath, "device")
        if not os.path.isdir(dev_dir):
            continue
        boot_vga = read_str(os.path.join(dev_dir, "boot_vga")) == "1"
        cards.append((boot_vga, dev_dir))

    if not cards:
        return None, None

    igpu = None
    dgpu = None
    unclassified = []

    for is_boot, dev_dir in cards:
        metrics = read_gpu_metrics(dev_dir)
        if is_boot and igpu is None:
            igpu = metrics
        else:
            unclassified.append(metrics)

    for metrics in unclassified:
        if igpu is None:
            igpu = metrics
        elif dgpu is None:
            dgpu = metrics

    return igpu, dgpu


def format_vram(used_bytes, total_bytes):
    """Format VRAM usage in GiB like '1.0/2G'."""
    if used_bytes is None or total_bytes is None or total_bytes <= 0:
        return "--"
    used_gb = used_bytes / (1024 ** 3)
    total_gb = total_bytes / (1024 ** 3)
    return f"{used_gb:.1f}/{total_gb:.0f}G"


def format_gpu_part(label, label_color, gpu, mode):
    """Format a single GPU segment matching Polybar modules-right."""
    if gpu is None:
        return None
    if gpu.get("suspended"):
        return f"%{{F{label_color}}}{label}%{{F-}} %{{F{MUTED}}}󰒲%{{F-}}"

    if mode == "vram":
        val = format_vram(gpu.get("vram_used"), gpu.get("vram_total"))
        return f"%{{F{label_color}}}{label}%{{F-}} %{{F{FG}}}{val}%{{F-}}"

    segments = []
    if gpu.get("temp") is not None:
        segments.append(f"{gpu['temp']}°C")
    if gpu.get("busy") is not None:
        segments.append(f"{gpu['busy']}%")
    val = " ".join(segments) if segments else "--"
    return f"%{{F{label_color}}}{label}%{{F-}} %{{F{FG}}}{val}%{{F-}}"


def render(igpu, dgpu, mode):
    """Render Dual-GPU output styled for Polybar modules-right."""
    temps = [
        g["temp"]
        for g in (igpu, dgpu)
        if g and not g.get("suspended") and g.get("temp") is not None
    ]
    max_temp = max(temps) if temps else 0
    if max_temp >= 75:
        icon_color = RED
    elif max_temp >= 65:
        icon_color = YELLOW
    else:
        icon_color = CYAN

    parts = []
    ig_part = format_gpu_part("iG", CYAN, igpu, mode)
    if ig_part:
        parts.append(ig_part)
    dg_part = format_gpu_part("dG", MAGENTA, dgpu, mode)
    if dg_part:
        parts.append(dg_part)

    if not parts:
        return f"%{{F{MUTED}}}GPU --%{{F-}}"

    return f" %{{F{MUTED}}}|%{{F-}} ".join(parts)


def format_gpu_detail(name, gpu):
    """Format multi-metric summary line for desktop notification."""
    if gpu is None:
        return f"{name}: not detected"
    if gpu.get("suspended"):
        return f"{name}: suspended (sleep)"
    temp_s = f"{gpu['temp']}°C" if gpu.get("temp") is not None else "--°C"
    busy_s = f"{gpu['busy']}%" if gpu.get("busy") is not None else "--%"
    vram_s = format_vram(gpu.get("vram_used"), gpu.get("vram_total"))
    return f"{name}: {temp_s} | Usage {busy_s} | VRAM {vram_s}"


def send_notification(igpu, dgpu):
    """Send desktop notification with full iGPU and dGPU details."""
    lines = [
        format_gpu_detail("iGPU", igpu),
        format_gpu_detail("dGPU", dgpu),
    ]
    try:
        subprocess.run(
            ["notify-send", "-a", "GPU Status", "Dual GPU", "\n".join(lines)],
            capture_output=True,
            timeout=1.0,
        )
    except Exception:
        pass


def main():
    if "--toggle" in sys.argv[1:]:
        toggle_mode()
        return

    igpu, dgpu = get_gpus()

    if "--notify" in sys.argv[1:]:
        send_notification(igpu, dgpu)
        return

    print(render(igpu, dgpu, get_mode()))


if __name__ == "__main__":
    main()
