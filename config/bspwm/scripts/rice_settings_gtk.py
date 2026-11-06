#!/usr/bin/env python3
"""Ultra-minimal floating GTK3 Rice Settings for bspwm."""

import os
import re
import subprocess
import threading

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")

from gi.repository import Gdk, GLib, Gtk  # noqa: E402

HOME = os.path.expanduser("~")
BSPWMRC_PATH = os.path.join(HOME, ".config/bspwm/bspwmrc")
PICOM_PATH = os.path.join(HOME, ".config/picom/picom.conf")
ALACRITTY_PATH = os.path.join(HOME, ".config/alacritty/alacritty.toml")
POLYBAR_CONF_PATH = os.path.join(HOME, ".config/polybar/config.ini")
POLYBAR_TOGGLE = os.path.join(HOME, ".config/polybar/script/toggle_polybar.sh")
POLYBAR_LAUNCH = os.path.join(HOME, ".config/polybar/launch.sh")
ISLAND_BIN = os.path.join(HOME, ".config/polybar/script/dynamic_island_rs/target/release/dynamic-island")
ISLAND_SCRIPT = os.path.join(HOME, ".config/polybar/script/dynamic_island_gtk.py")
ISLAND_DISABLED = os.path.join(HOME, ".config/polybar/island-disabled")
ISLAND_TOGGLE = os.path.join(HOME, ".config/polybar/script/set_island.sh")

BAR_MODES = {
    "Top": ("top", "false", "100%", "0%", "0", "0"),
    "Bottom": ("bottom", "true", "100%", "0%", "0", "0"),
}

CSS = b"""
window, .background {
    background-color: #1a1b26;
    color: #c0caf5;
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrains Mono", monospace;
    font-size: 8.5pt;
}
stackswitcher {
    background-color: #16161e;
    border-radius: 7px;
    padding: 2px;
}
stackswitcher button {
    background-color: transparent;
    border: none;
    border-radius: 5px;
    padding: 3px 9px;
    color: #565f89;
    background-image: none;
    box-shadow: none;
}
stackswitcher button:checked {
    background-color: #24283b;
    color: #7aa2f7;
    font-weight: bold;
}
.card {
    background-color: #24283b;
    border-radius: 8px;
    padding: 10px 12px;
}
button {
    background-color: #292e42;
    color: #c0caf5;
    border: none;
    border-radius: 6px;
    padding: 4px 10px;
    background-image: none;
    box-shadow: none;
}
button:hover {
    background-color: #333952;
}
button.accent {
    background-color: #7aa2f7;
    color: #1a1b26;
    font-weight: bold;
}
scale trough {
    background-color: #16161e;
    border-radius: 3px;
    min-height: 4px;
}
scale highlight {
    background-color: #7aa2f7;
    border-radius: 3px;
}
scale slider {
    background-color: #c0caf5;
    border: 2px solid #7aa2f7;
    border-radius: 50%;
    min-width: 11px;
    min-height: 11px;
}
switch {
    background-color: #16161e;
    border-radius: 10px;
}
switch:checked {
    background-color: #7aa2f7;
}
"""


def read_text(path):
    try:
        with open(path, "r", encoding="utf-8") as f:
            return f.read()
    except OSError:
        return ""


def write_text(path, content):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(content)


def run_bg(cmd):
    subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


class RiceSettingsWindow(Gtk.Window):
    def __init__(self):
        super().__init__(title="Rice")
        self.set_wmclass("rice-settings", "RiceSettings")
        self.set_type_hint(Gdk.WindowTypeHint.DIALOG)
        self.set_decorated(False)
        self.set_resizable(False)
        self.set_default_size(330, 210)
        self.set_position(Gtk.WindowPosition.CENTER)

        provider = Gtk.CssProvider()
        provider.load_from_data(CSS)
        Gtk.StyleContext.add_provider_for_screen(
            Gdk.Screen.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

        outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        outer.set_margin_top(10)
        outer.set_margin_bottom(10)
        outer.set_margin_start(10)
        outer.set_margin_end(10)
        self.add(outer)

        stack = Gtk.Stack()
        stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        stack.set_transition_duration(100)

        switcher = Gtk.StackSwitcher()
        switcher.set_stack(stack)
        switcher.set_halign(Gtk.Align.CENTER)
        outer.pack_start(switcher, False, False, 0)
        outer.pack_start(stack, True, True, 0)

        stack.add_titled(self._build_bspwm_tab(), "bspwm", "BSPWM")
        stack.add_titled(self._build_picom_tab(), "picom", "Picom")
        stack.add_titled(self._build_alacritty_tab(), "term", "Term")
        stack.add_titled(self._build_bar_tab(), "bar", "Bar")

        self.connect("key-press-event", self._on_key_press)
        self.connect("destroy", Gtk.main_quit)
        self.show_all()

    def _on_key_press(self, _widget, event):
        if event.keyval == Gdk.KEY_Escape:
            Gtk.main_quit()
            return True
        return False

    def _make_card(self):
        card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7)
        card.get_style_context().add_class("card")
        return card

    def _slider_row(self, label_text, min_v, max_v, step, value, digits=0, on_change=None):
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        lbl = Gtk.Label(label=label_text, xalign=0)
        lbl.set_size_request(90, -1)
        adj = Gtk.Adjustment(value=value, lower=min_v, upper=max_v, step_increment=step, page_increment=step * 2)
        scale = Gtk.Scale(orientation=Gtk.Orientation.HORIZONTAL, adjustment=adj)
        scale.set_digits(digits)
        scale.set_value_pos(Gtk.PositionType.RIGHT)
        scale.set_hexpand(True)
        if on_change is not None:
            scale.connect("value-changed", lambda s: on_change(s.get_value()))
        row.pack_start(lbl, False, False, 0)
        row.pack_start(scale, True, True, 0)
        return row, scale

    def _switch_row(self, label_text, active):
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        lbl = Gtk.Label(label=label_text, xalign=0)
        lbl.set_hexpand(True)
        sw = Gtk.Switch()
        sw.set_active(active)
        row.pack_start(lbl, True, True, 0)
        row.pack_start(sw, False, False, 0)
        return row, sw

    # --- BSPWM ---
    def _read_bspwm_val(self, key, default):
        m = re.search(rf"bspc\s+config\s+{re.escape(key)}\s+([^\s#]+)", read_text(BSPWMRC_PATH))
        return m.group(1).strip('"').strip("'") if m else default

    def _update_bspwmrc(self, key, value):
        txt = read_text(BSPWMRC_PATH)
        pat = rf"(bspc\s+config\s+{re.escape(key)}\s+)[^\n]+"
        if txt and re.search(pat, txt):
            write_text(BSPWMRC_PATH, re.sub(pat, rf"\g<1>{value}", txt))

    def _build_bspwm_tab(self):
        card = self._make_card()
        gap = float(self._read_bspwm_val("window_gap", "3"))
        border = float(self._read_bspwm_val("border_width", "1"))
        ratio = float(self._read_bspwm_val("split_ratio", "0.52"))

        def apply_bspwm(key, val_str):
            run_bg(["bspc", "config", key, val_str])
            self._update_bspwmrc(key, val_str)

        r1, _ = self._slider_row("Gap", 0, 30, 1, gap, 0, lambda v: apply_bspwm("window_gap", str(int(v))))
        r2, _ = self._slider_row("Border", 0, 6, 1, border, 0, lambda v: apply_bspwm("border_width", str(int(v))))
        r3, _ = self._slider_row("Ratio", 0.30, 0.70, 0.02, ratio, 2, lambda v: apply_bspwm("split_ratio", f"{v:.2f}"))
        for r in (r1, r2, r3):
            card.pack_start(r, False, False, 0)
        return card

    # --- Picom ---
    def _read_picom_val(self, key, default):
        m = re.search(rf"^\s*{re.escape(key)}\s*=\s*([^;\n]+);", read_text(PICOM_PATH), re.MULTILINE)
        return m.group(1).strip() if m else default

    def _read_picom_rule_val(self, key, default, near_match=None):
        txt = read_text(PICOM_PATH)
        if near_match:
            m = re.search(rf"{re.escape(near_match)}[^}}]*?{re.escape(key)}\s*=\s*([^;\n]+);", txt, re.DOTALL)
            if m:
                return m.group(1).strip()
        m = re.search(rf"^\s*{re.escape(key)}\s*=\s*([^;\n]+);", txt, re.MULTILINE)
        return m.group(1).strip() if m else default

    def _build_picom_tab(self):
        card = self._make_card()
        blur = float(self._read_picom_val("blur-strength", "4"))
        radius = float(self._read_picom_rule_val("corner-radius", "4"))
        term_op = float(self._read_picom_rule_val("opacity", "0.82", near_match="Alacritty"))
        shadow = self._read_picom_val("shadow", "false") == "true"

        r1, self.p_blur = self._slider_row("Blur", 0, 12, 1, blur, 0)
        r2, self.p_rad = self._slider_row("Radius", 0, 20, 1, radius, 0)
        r3, self.p_op = self._slider_row("Term Op", 0.50, 1.00, 0.02, term_op, 2)
        r4, self.p_shad = self._switch_row("Shadow", shadow)

        btn = Gtk.Button(label="Apply Picom")
        btn.get_style_context().add_class("accent")
        btn.connect("clicked", self._on_save_picom)
        for r in (r1, r2, r3, r4, btn):
            card.pack_start(r, False, False, 0)
        return card

    def _on_save_picom(self, _btn):
        txt = read_text(PICOM_PATH)
        if not txt:
            return
        txt = re.sub(r"(^\s*blur-strength\s*=\s*)[^;]+;", rf"\g<1>{int(self.p_blur.get_value())};", txt, flags=re.MULTILINE)
        txt = re.sub(r"(^\s*shadow\s*=\s*)[^;]+;", rf"\g<1>{'true' if self.p_shad.get_active() else 'false'};", txt, flags=re.MULTILINE)
        txt = re.sub(r"(^\s*corner-radius\s*=\s*)[^;]+;", rf"\g<1>{int(self.p_rad.get_value())};", txt, count=1, flags=re.MULTILINE)
        txt = re.sub(
            r"(match\s*=\s*\"class_g = 'Alacritty'[^\n]*\n\s*opacity\s*=\s*)[^;]+;",
            rf"\g<1>{self.p_op.get_value():.2f};",
            txt,
        )
        write_text(PICOM_PATH, txt)

        def restart():
            subprocess.run(["pkill", "-x", "picom"], stderr=subprocess.DEVNULL)
            subprocess.Popen(["picom", "--config", PICOM_PATH], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        threading.Thread(target=restart, daemon=True).start()

    # --- Terminal ---
    def _read_alacritty_val(self, section, key, default):
        txt = read_text(ALACRITTY_PATH)
        m = re.search(rf"\[{re.escape(section)}\][^\[]*?^{re.escape(key)}\s*=\s*([^\n#]+)", txt, re.MULTILINE | re.DOTALL)
        return m.group(1).strip() if m else default

    def _update_alacritty_val(self, section, key, val_str):
        txt = read_text(ALACRITTY_PATH)
        pat = rf"(\[{re.escape(section)}\][^\[]*?^{re.escape(key)}\s*=\s*)[^\n#]+"
        if txt and re.search(pat, txt, re.MULTILINE | re.DOTALL):
            write_text(ALACRITTY_PATH, re.sub(pat, rf"\g<1>{val_str}", txt, count=1, flags=re.MULTILINE | re.DOTALL))

    def _build_alacritty_tab(self):
        card = self._make_card()
        fsize = float(self._read_alacritty_val("font", "size", "10.4"))
        opacity = float(self._read_alacritty_val("window", "opacity", "1"))
        pad_x = float(self._read_alacritty_val("window.padding", "x", "20"))
        pad_y = float(self._read_alacritty_val("window.padding", "y", "15"))

        r1, _ = self._slider_row("Font", 7.0, 18.0, 0.2, fsize, 1, lambda v: self._update_alacritty_val("font", "size", f"{v:.1f}"))
        r2, _ = self._slider_row("Opacity", 0.50, 1.00, 0.02, opacity, 2, lambda v: self._update_alacritty_val("window", "opacity", f"{v:.2f}"))
        r3, _ = self._slider_row("Pad X", 0, 40, 1, pad_x, 0, lambda v: self._update_alacritty_val("window.padding", "x", str(int(v))))
        r4, _ = self._slider_row("Pad Y", 0, 40, 1, pad_y, 0, lambda v: self._update_alacritty_val("window.padding", "y", str(int(v))))
        for r in (r1, r2, r3, r4):
            card.pack_start(r, False, False, 0)
        return card

    # --- Bar & Island ---
    def _set_polybar_kv(self, txt, key, val):
        pat = rf"(^\[bar/main\][^\[]*?^{re.escape(key)}\s*=\s*)[^\n]+"
        if re.search(pat, txt, re.MULTILINE | re.DOTALL):
            return re.sub(pat, rf"\g<1>{val}", txt, count=1, flags=re.MULTILINE | re.DOTALL)
        return re.sub(r"(^\[bar/main\]\s*\n)", rf"\g<1>{key} = {val}\n", txt, count=1, flags=re.MULTILINE)

    def _apply_bar_mode(self, mode_key):
        mode_id, bottom, width, radius, off_x, off_y = BAR_MODES[mode_key]
        txt = read_text(POLYBAR_CONF_PATH)
        if txt:
            for k, v in (
                ("bottom", bottom),
                ("width", width),
                ("radius", radius),
                ("offset-x", off_x),
                ("offset-y", off_y),
            ):
                txt = self._set_polybar_kv(txt, k, v)
            write_text(POLYBAR_CONF_PATH, txt)
        write_text("/tmp/polybar_mode", mode_id)

        def reload_bar():
            subprocess.run(
                ["sh", "-c", "for m in $(bspc query -M 2>/dev/null); do bspc config -m \"$m\" top_padding 0; bspc config -m \"$m\" bottom_padding 0; done"],
                stderr=subprocess.DEVNULL,
            )
            subprocess.Popen(["bash", POLYBAR_LAUNCH], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if os.path.exists(ISLAND_DISABLED):
                return
            if os.path.isfile(ISLAND_BIN) and os.access(ISLAND_BIN, os.X_OK):
                subprocess.Popen([ISLAND_BIN], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            else:
                subprocess.Popen(["python3", "-B", ISLAND_SCRIPT], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        threading.Thread(target=reload_bar, daemon=True).start()

    def _build_bar_tab(self):
        card = self._make_card()

        pos_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        for label in ("Top", "Bottom"):
            btn = Gtk.Button(label=label)
            btn.connect("clicked", lambda _b, m=label: self._apply_bar_mode(m))
            pos_row.pack_start(btn, True, True, 0)
        card.pack_start(pos_row, False, False, 0)

        island_row, island_switch = self._switch_row("Dynamic Island", not os.path.exists(ISLAND_DISABLED))
        island_switch.connect("notify::active", lambda sw, _param: run_bg(
            ["bash", ISLAND_TOGGLE, "on" if sw.get_active() else "off"]
        ))
        card.pack_start(island_row, False, False, 0)

        for label, cb, accent in (
            ("Toggle Polybar", lambda _b: run_bg(["bash", POLYBAR_TOGGLE]), False),
            ("Restart Polybar", lambda _b: run_bg(["bash", POLYBAR_LAUNCH]), False),
            ("Restart Island", lambda _b: run_bg(["bash", ISLAND_TOGGLE, "on"]) if island_switch.get_active() else None, True),

        ):
            btn = Gtk.Button(label=label)
            if accent:
                btn.get_style_context().add_class("accent")
            btn.connect("clicked", cb)
            card.pack_start(btn, False, False, 0)
        return card


def main():
    RiceSettingsWindow()
    Gtk.main()


if __name__ == "__main__":
    main()
