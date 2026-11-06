use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;

use cairo::Context;
use chrono::Local;
use gdk::prelude::GdkContextExt;
use pango::{Alignment, EllipsizeMode, FontDescription, Layout};

use crate::sys_helpers::read_uptime_str;
use crate::types::*;

thread_local! {
    static FONT_CACHE: RefCell<HashMap<(i32, bool), FontDescription>> = RefCell::new(HashMap::new());
}

fn get_font_desc(size_pt: f64, bold: bool) -> FontDescription {
    let key = ((size_pt * 10.0).round() as i32, bold);
    FONT_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(desc) = map.get(&key) {
            return desc.clone();
        }
        let weight = if bold { "Bold " } else { "" };
        let desc = FontDescription::from_string(&format!("{FONT_FAMILY} {weight}{size_pt}"));
        map.insert(key, desc.clone());
        desc
    })
}

fn make_layout(
    cr: &Context,
    text: &str,
    size_pt: f64,
    max_w: Option<f64>,
    bold: bool,
    align_center: bool,
    single_line: bool,
) -> Layout {
    let layout = pangocairo::functions::create_layout(cr);
    layout.set_font_description(Some(&get_font_desc(size_pt, bold)));
    if single_line {
        layout.set_single_paragraph_mode(true);
    }
    if let Some(mw) = max_w {
        if mw > 0.0 {
            layout.set_width((mw * pango::SCALE as f64) as i32);
            layout.set_ellipsize(EllipsizeMode::End);
        }
    }
    if align_center {
        layout.set_alignment(Alignment::Center);
    }
    layout.set_text(text);
    layout
}

pub fn measure_text(cr: &Context, text: &str, size_pt: f64, max_w: Option<f64>, bold: bool) -> (f64, f64) {
    let layout = make_layout(cr, text, size_pt, max_w, bold, false, true);
    let (_, logical) = layout.pixel_extents();
    (logical.width() as f64, logical.height() as f64)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    cr: &Context,
    text: &str,
    x: f64,
    y: f64,
    size_pt: f64,
    rgba: (f64, f64, f64, f64),
    max_w: Option<f64>,
    bold: bool,
    align_center: bool,
    vcenter: bool,
    ink_vcenter: bool,
) -> (f64, f64) {
    let layout = make_layout(cr, text, size_pt, max_w, bold, align_center, true);
    let (ink, logical) = layout.pixel_extents();
    let draw_y = if ink_vcenter && ink.height() > 0 {
        y - (ink.y() as f64 + ink.height() as f64 / 2.0)
    } else if vcenter {
        y - logical.height() as f64 / 2.0
    } else {
        y
    };
    let _ = cr.save();
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    cr.move_to(x, draw_y);
    pangocairo::functions::show_layout(cr, &layout);
    let _ = cr.restore();
    (logical.width() as f64, logical.height() as f64)
}

pub fn draw_centered_glyph(cr: &Context, text: &str, cx: f64, cy: f64, size_pt: f64, rgba: (f64, f64, f64, f64)) {
    let layout = make_layout(cr, text, size_pt, None, false, false, true);
    let (ink, _) = layout.pixel_extents();
    let draw_x = cx - (ink.x() as f64 + ink.width() as f64 / 2.0);
    let draw_y = cy - (ink.y() as f64 + ink.height() as f64 / 2.0);
    let _ = cr.save();
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    cr.move_to(draw_x, draw_y);
    pangocairo::functions::show_layout(cr, &layout);
    let _ = cr.restore();
}

pub fn current_ear(h: f64, r: f64) -> f64 {
    if h <= BAR_H + 1.0 {
        return 0.0;
    }
    0.0f64.max(12.0f64.min((h - BAR_H) * 0.45).min(h - BAR_H - r))
}

pub fn notch_path(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64, ear: f64) {
    let r = r.max(0.0).min(w / 2.0).min(h);
    let ear = ear.max(0.0).min((h - BAR_H - r).max(0.0));
    cr.new_path();
    if ear > 0.5 && h > BAR_H + ear + r {
        cr.move_to(x - ear, y);
        cr.line_to(x + w + ear, y);
        cr.line_to(x + w + ear, y + BAR_H);
        cr.arc_negative(x + w + ear, y + BAR_H + ear, ear, -PI / 2.0, -PI);
        cr.line_to(x + w, y + h - r);
        cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
        cr.line_to(x + r, y + h);
        cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
        cr.line_to(x, y + BAR_H + ear);
        cr.arc_negative(x - ear, y + BAR_H + ear, ear, 0.0, -PI / 2.0);
        cr.line_to(x - ear, y);
    } else {
        cr.move_to(x, y);
        cr.line_to(x + w, y);
        cr.line_to(x + w, y + h - r);
        cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
        cr.line_to(x + r, y + h);
        cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
        cr.line_to(x, y);
    }
    cr.close_path();
}

pub fn notch_path_bottom(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64, ear: f64) {
    let r = r.max(0.0).min(w / 2.0).min(h);
    let ear = ear.max(0.0).min((h - BAR_H - r).max(0.0));
    let by = y + h;
    cr.new_path();
    if ear > 0.5 && h > BAR_H + ear + r {
        cr.move_to(x - ear, by);
        cr.line_to(x + w + ear, by);
        cr.line_to(x + w + ear, by - BAR_H);
        cr.arc(x + w + ear, by - BAR_H - ear, ear, PI / 2.0, PI);
        cr.line_to(x + w, y + r);
        cr.arc_negative(x + w - r, y + r, r, 0.0, -PI / 2.0);
        cr.line_to(x + r, y);
        cr.arc_negative(x + r, y + r, r, -PI / 2.0, -PI);
        cr.line_to(x, by - BAR_H - ear);
        cr.arc(x - ear, by - BAR_H - ear, ear, 0.0, PI / 2.0);
        cr.line_to(x - ear, by);
    } else {
        cr.move_to(x, by);
        cr.line_to(x + w, by);
        cr.line_to(x + w, y + r);
        cr.arc_negative(x + w - r, y + r, r, 0.0, -PI / 2.0);
        cr.line_to(x + r, y);
        cr.arc_negative(x + r, y + r, r, -PI / 2.0, -PI);
        cr.line_to(x, by);
    }
    cr.close_path();
}

pub fn rounded_rect_path(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    cr.new_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

fn draw_media_icon(cr: &Context, kind: &str, cx: f64, cy: f64, size: f64, rgba: (f64, f64, f64, f64)) {
    let _ = cr.save();
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    match kind {
        "play" => {
            let h = size * 0.95;
            let w = size * 0.85;
            let left = cx - w * 0.40;
            cr.new_path();
            cr.move_to(left, cy - h / 2.0);
            cr.line_to(left + w, cy);
            cr.line_to(left, cy + h / 2.0);
            cr.close_path();
            let _ = cr.fill();
        }
        "pause" => {
            let bar_w = 2.2f64.max(size * 0.24);
            let bar_h = size * 0.92;
            let gap = 2.2f64.max(size * 0.24);
            rounded_rect_path(cr, cx - gap / 2.0 - bar_w, cy - bar_h / 2.0, bar_w, bar_h, bar_w / 2.0);
            let _ = cr.fill();
            rounded_rect_path(cr, cx + gap / 2.0, cy - bar_h / 2.0, bar_w, bar_h, bar_w / 2.0);
            let _ = cr.fill();
        }
        "prev" => {
            let bar_w = 1.8f64.max(size * 0.18);
            let h = size * 0.85;
            let tri_w = size * 0.56;
            let total_w = bar_w + 1.5 + tri_w;
            let left = cx - total_w / 2.0;
            rounded_rect_path(cr, left, cy - h / 2.0, bar_w, h, bar_w / 2.0);
            let _ = cr.fill();
            let tri_right = left + total_w;
            let tri_left = tri_right - tri_w;
            cr.new_path();
            cr.move_to(tri_left, cy);
            cr.line_to(tri_right, cy - h / 2.0);
            cr.line_to(tri_right, cy + h / 2.0);
            cr.close_path();
            let _ = cr.fill();
        }
        "next" => {
            let bar_w = 1.8f64.max(size * 0.18);
            let h = size * 0.85;
            let tri_w = size * 0.56;
            let total_w = tri_w + 1.5 + bar_w;
            let left = cx - total_w / 2.0;
            cr.new_path();
            cr.move_to(left, cy - h / 2.0);
            cr.line_to(left + tri_w, cy);
            cr.line_to(left, cy + h / 2.0);
            cr.close_path();
            let _ = cr.fill();
            rounded_rect_path(cr, left + tri_w + 1.5, cy - h / 2.0, bar_w, h, bar_w / 2.0);
            let _ = cr.fill();
        }
        _ => {}
    }
    let _ = cr.restore();
}

pub fn draw_cava_bars(
    cr: &Context,
    bars: &[f64; CAVA_BAR_COUNT],
    x: f64,
    center_y: f64,
    max_h: f64,
    rgba: (f64, f64, f64, f64),
    bar_w: f64,
    gap: f64,
) -> f64 {
    let _ = cr.save();
    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
    for (i, &level) in bars.iter().enumerate() {
        let lvl = level.clamp(0.12, 1.0);
        let bh = 2.5f64.max(lvl * max_h);
        let bx = x + i as f64 * (bar_w + gap);
        let by = center_y - bh / 2.0;
        rounded_rect_path(cr, bx, by, bar_w, bh, bar_w / 2.0);
        let _ = cr.fill();
    }
    let _ = cr.restore();
    CAVA_BAR_COUNT as f64 * bar_w + (CAVA_BAR_COUNT - 1) as f64 * gap
}

pub fn draw_hud(cr: &Context, hud: &HudState, px: f64, py: f64, pw: f64, ph: f64) {
    let cy = py + ph / 2.0;
    draw_centered_glyph(cr, &hud.icon, px + 18.0, cy, 9.0, hex_to_rgba(&hud.accent, 1.0));
    if let Some(pct) = hud.pct {
        let pct_str = hud.pct_label.clone().unwrap_or_else(|| format!("{pct}%"));
        let (tw, _) = draw_text(cr, &pct_str, px + 34.0, cy, 8.0, hex_to_rgba(FG_HEX, 1.0), None, false, false, false, true);
        let bar_x = px + 42.0 + tw;
        let bar_w = 40.0f64.max((px + pw - 12.0) - bar_x);
        let bar_y = cy - 2.5;
        rounded_rect_path(cr, bar_x, bar_y, bar_w, 5.0, 2.5);
        let bg = hex_to_rgba(PILL_BG_HEX, 1.0);
        cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
        let _ = cr.fill();
        let fill_w = 4.0f64.max(bar_w * (pct as f64 / 100.0).clamp(0.0, 1.0));
        rounded_rect_path(cr, bar_x, bar_y, fill_w, 5.0, 2.5);
        let ac = hex_to_rgba(&hud.accent, 1.0);
        cr.set_source_rgba(ac.0, ac.1, ac.2, ac.3);
        let _ = cr.fill();
    } else {
        draw_text(
            cr,
            &hud.label,
            px + 34.0,
            cy,
            8.0,
            hex_to_rgba(FG_HEX, 1.0),
            Some(pw - 46.0),
            false,
            false,
            false,
            true,
        );
    }
}

pub fn draw_usb_hud(
    cr: &Context,
    usb: &UsbHud,
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    hover_btn: Option<&str>,
    usb_hits: &mut HitMap,
) {
    let alpha = ((ph - 18.0) / (USB_HUD_H - 18.0)).clamp(0.0, 1.0);
    if alpha <= 0.02 {
        return;
    }
    let cy = py + ph / 2.0;
    let pad_x = 12.0;
    let ico_size = 30.0;
    let ico_x = px + pad_x;
    let ico_y = cy - ico_size / 2.0;

    rounded_rect_path(cr, ico_x, ico_y, ico_size, ico_size, 8.0);
    let bg = hex_to_rgba(PILL_BG_HEX, alpha);
    cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
    let _ = cr.fill();
    draw_centered_glyph(cr, "󰕓", ico_x + ico_size / 2.0, cy, 13.0, hex_to_rgba(CYAN_HEX, alpha));

    let btn_h = 24.0;
    let btn_y = cy - btn_h / 2.0;
    let eject_w = 50.0;
    let open_w = 48.0;
    let eject_x = px + pw - pad_x - eject_w;
    let open_x = eject_x - 6.0 - open_w;

    usb_hits.clear();
    usb_hits.insert("usb_open", Rect { x1: open_x, y1: btn_y, x2: open_x + open_w, y2: btn_y + btn_h });
    usb_hits.insert("usb_eject", Rect { x1: eject_x, y1: btn_y, x2: eject_x + eject_w, y2: btn_y + btn_h });

    for (key, bx, bw, label, col) in [
        ("usb_open", open_x, open_w, "Open", BLUE_HEX),
        ("usb_eject", eject_x, eject_w, "Eject", RED_HEX),
    ] {
        let hov = hover_btn == Some(key);
        rounded_rect_path(cr, bx, btn_y, bw, btn_h, 7.0);
        let fill = hex_to_rgba(col, alpha * if hov { 0.28 } else { 0.16 });
        cr.set_source_rgba(fill.0, fill.1, fill.2, fill.3);
        let _ = cr.fill_preserve();
        let stroke = hex_to_rgba(col, alpha * if hov { 0.85 } else { 0.45 });
        cr.set_source_rgba(stroke.0, stroke.1, stroke.2, stroke.3);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        draw_text(
            cr,
            label,
            bx + 4.0,
            cy,
            7.2,
            hex_to_rgba(col, alpha),
            Some(bw - 8.0),
            true,
            true,
            false,
            true,
        );
    }

    let tx = ico_x + ico_size + 10.0;
    let tw = 40.0f64.max(open_x - tx - 8.0);
    draw_text(cr, &usb.label, tx, py + 11.0, 8.2, hex_to_rgba(FG_HEX, alpha), Some(tw), true, false, false, false);
    let sub = if usb.mountpoint.is_empty() { "USB Drive" } else { "Mounted" };
    draw_text(cr, sub, tx, py + 27.0, 7.0, hex_to_rgba(CYAN_HEX, alpha), Some(tw), false, false, false, false);
}

pub fn draw_notification(
    cr: &Context,
    notif: &NotifItem,
    notif_pixbuf: Option<&gdk_pixbuf::Pixbuf>,
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    notif_hovered: bool,
    remaining_ratio: f64,
) {
    if notif.dnd {
        let cy = py + ph / 2.0;
        draw_centered_glyph(cr, "󰂛", px + 14.0, cy, 8.5, hex_to_rgba(RED_HEX, 0.85));
        let summary = if !notif.summary.is_empty() { &notif.summary } else { &notif.body };
        let line = if !notif.app.is_empty() && !summary.is_empty() {
            format!("{}: {}", notif.app, summary)
        } else if !summary.is_empty() {
            summary.to_string()
        } else {
            notif.app.clone()
        };
        draw_text(
            cr,
            &line,
            px + 26.0,
            cy,
            7.5,
            hex_to_rgba(FG_DIM_HEX, 1.0),
            Some(40.0f64.max(pw - 36.0)),
            false,
            false,
            true,
            false,
        );
        return;
    }

    let alpha = ((ph - 24.0) / (NOTIF_EXP_H - 24.0)).clamp(0.0, 1.0);
    if alpha <= 0.02 {
        return;
    }
    let accent_rgba = hex_to_rgba(&notif.accent, alpha);
    let pad_x = 14.0;
    let icon_size = 40.0;
    let icon_x = px + pad_x;
    let icon_y = py + (ph - 6.0 - icon_size) / 2.0;

    let _ = cr.save();
    rounded_rect_path(cr, icon_x, icon_y, icon_size, icon_size, 11.0);
    cr.clip();
    if let Some(pb) = notif_pixbuf {
        cr.set_source_pixbuf(pb, icon_x, icon_y);
        let _ = cr.paint_with_alpha(alpha);
    } else {
        let bg = hex_to_rgba(PILL_BG_HEX, alpha);
        cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
        let _ = cr.paint();
        draw_centered_glyph(cr, &notif.icon, icon_x + icon_size / 2.0, icon_y + icon_size / 2.0, 15.0, accent_rgba);
    }
    let _ = cr.restore();

    let text_x = icon_x + icon_size + 12.0;
    let text_w = 60.0f64.max((px + pw - pad_x) - text_x);
    let app = if notif.app.is_empty() { "Notification" } else { &notif.app };
    let top_y = py + 12.0;
    draw_text(cr, app, text_x, top_y, 7.0, accent_rgba, Some(text_w), true, false, false, false);
    if !notif.summary.is_empty() {
        draw_text(cr, &notif.summary, text_x, top_y + 13.0, 8.0, hex_to_rgba(FG_HEX, alpha), Some(text_w), true, false, false, false);
    }
    if !notif.body.is_empty() {
        let body_y = top_y + if !notif.summary.is_empty() { 30.0 } else { 15.0 };
        let layout = make_layout(cr, &notif.body, 7.5, Some(text_w), false, false, false);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_height(-2);
        let _ = cr.save();
        let c = hex_to_rgba(FG_DIM_HEX, alpha);
        cr.set_source_rgba(c.0, c.1, c.2, c.3);
        cr.move_to(text_x, body_y);
        pangocairo::functions::show_layout(cr, &layout);
        let _ = cr.restore();
    }

    let bar_x = px + pad_x;
    let bar_w = 40.0f64.max(pw - 2.0 * pad_x);
    let bar_y = py + ph - 7.0;
    rounded_rect_path(cr, bar_x, bar_y, bar_w, 2.0, 1.0);
    let bg = hex_to_rgba(PILL_BG_HEX, alpha);
    cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
    let _ = cr.fill();

    let ratio = if notif_hovered { 1.0 } else { remaining_ratio.clamp(0.0, 1.0) };
    if ratio > 0.0 {
        let fill_w = 2.0f64.max(bar_w * ratio);
        rounded_rect_path(cr, bar_x, bar_y, fill_w, 2.0, 1.0);
        let fg = hex_to_rgba(&notif.accent, alpha * 0.5);
        cr.set_source_rgba(fg.0, fg.1, fg.2, fg.3);
        let _ = cr.fill();
    }
}

pub fn draw_controls_collapsed(cr: &Context, st: &ControlState, px: f64, py: f64, pw: f64, ph: f64, alpha: f64) {
    let cy = py + ph / 2.0;
    let items = [
        (if st.wifi_on { "󰤨" } else { "󰤭" }, if st.wifi_on { BLUE_HEX } else { MUTED_HEX }),
        (if st.bt_on { "󰂯" } else { "󰂲" }, if st.bt_on { CYAN_HEX } else { MUTED_HEX }),
        (if st.dnd_on { "󰂛" } else { "󰂚" }, if st.dnd_on { RED_HEX } else { FG_DIM_HEX }),
        (if st.caffeine_on { "󰅶" } else { "󰛊" }, if st.caffeine_on { YELLOW_HEX } else { MUTED_HEX }),
    ];
    draw_text(cr, "Controls", px + 14.0, cy, 7.5, hex_to_rgba(FG_HEX, alpha), None, true, false, false, true);
    let start_x = px + pw - 16.0 - (items.len() - 1) as f64 * 20.0;
    for (idx, (ico, col)) in items.iter().enumerate() {
        draw_centered_glyph(cr, ico, start_x + idx as f64 * 20.0, cy, 8.8, hex_to_rgba(col, alpha));
    }
}

pub fn draw_controls_expanded(
    cr: &Context,
    st: &ControlState,
    px: f64,
    py: f64,
    pw: f64,
    alpha: f64,
    hover_btn: Option<&str>,
    ctrl_hits: &mut HitMap,
) {
    let pad_x = 14.0;
    let gap = 6.0;
    let tile_w = (pw - 2.0 * pad_x - 3.0 * gap) / 4.0;
    let tile_h = 54.0;
    let tile_y = py + 12.0;

    let wifi_sub = if st.wifi_on {
        if st.wifi_ssid.is_empty() { "On" } else { &st.wifi_ssid }
    } else {
        "Off"
    };

    let tiles = [
        ("wifi", if st.wifi_on { "󰤨" } else { "󰤭" }, "Wi-Fi", wifi_sub, st.wifi_on, BLUE_HEX),
        ("bt", if st.bt_on { "󰂯" } else { "󰂲" }, "BT", if st.bt_on { "On" } else { "Off" }, st.bt_on, CYAN_HEX),
        ("dnd", if st.dnd_on { "󰂛" } else { "󰂚" }, "DND", if st.dnd_on { "On" } else { "Off" }, st.dnd_on, RED_HEX),
        ("caffeine", if st.caffeine_on { "󰅶" } else { "󰛊" }, "Awake", if st.caffeine_on { "On" } else { "Off" }, st.caffeine_on, YELLOW_HEX),
    ];

    ctrl_hits.clear();
    for (i, (key, ico, title, sub, active, accent)) in tiles.iter().enumerate() {
        let tx = px + pad_x + i as f64 * (tile_w + gap);
        ctrl_hits.insert(key, Rect { x1: tx, y1: tile_y, x2: tx + tile_w, y2: tile_y + tile_h });
        let is_hover = hover_btn == Some(*key);

        rounded_rect_path(cr, tx, tile_y, tile_w, tile_h, 11.0);
        let fill = if *active {
            hex_to_rgba(accent, alpha * if is_hover { 0.26 } else { 0.18 })
        } else {
            hex_to_rgba(PILL_BG_HEX, alpha * if is_hover { 1.0 } else { 0.85 })
        };
        cr.set_source_rgba(fill.0, fill.1, fill.2, fill.3);
        let _ = cr.fill_preserve();
        if *active || is_hover {
            let stroke = hex_to_rgba(if *active { accent } else { BORDER_HEX }, alpha * 0.75);
            cr.set_source_rgba(stroke.0, stroke.1, stroke.2, stroke.3);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        } else {
            cr.new_path();
        }

        let ico_col = hex_to_rgba(if *active { accent } else { MUTED_HEX }, alpha);
        draw_centered_glyph(cr, ico, tx + tile_w / 2.0, tile_y + 15.0, 11.5, ico_col);
        draw_text(
            cr,
            title,
            tx + 4.0,
            tile_y + 32.0,
            7.2,
            hex_to_rgba(if *active { FG_HEX } else { FG_DIM_HEX }, alpha),
            Some(tile_w - 8.0),
            true,
            true,
            false,
            true,
        );
        draw_text(
            cr,
            sub,
            tx + 4.0,
            tile_y + 44.0,
            6.5,
            hex_to_rgba(if *active { accent } else { MUTED_HEX }, alpha),
            Some(tile_w - 8.0),
            false,
            true,
            false,
            true,
        );
    }

    let row_y = tile_y + tile_h + 12.0;
    let slider_w = (pw - 2.0 * pad_x - 10.0) / 2.0;
    let slider_h = 24.0;
    let sliders = [
        ("bright_bar", px + pad_x, "󰃠", st.bright, YELLOW_HEX, false),
        (
            "vol_bar",
            px + pad_x + slider_w + 10.0,
            if st.vol_muted { "" } else { "" },
            st.vol,
            if st.vol_muted { RED_HEX } else { MAGENTA_HEX },
            st.vol_muted,
        ),
    ];

    for (key, sx, ico, val, accent, muted) in sliders {
        rounded_rect_path(cr, sx, row_y, slider_w, slider_h, 9.0);
        let bg = hex_to_rgba(PILL_BG_HEX, alpha * if hover_btn == Some(key) { 1.0 } else { 0.85 });
        cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
        let _ = cr.fill();

        let cy = row_y + slider_h / 2.0;
        draw_centered_glyph(cr, ico, sx + 14.0, cy, 8.8, hex_to_rgba(accent, alpha));
        let bar_x = sx + 26.0;
        let bar_w = 30.0f64.max(slider_w - 64.0);
        let bar_y = cy - 2.5;
        ctrl_hits.insert(key, Rect { x1: bar_x, y1: row_y, x2: bar_x + bar_w, y2: row_y + slider_h });

        rounded_rect_path(cr, bar_x, bar_y, bar_w, 5.0, 2.5);
        cr.set_source_rgba(0.10, 0.11, 0.15, alpha);
        let _ = cr.fill();
        let fill_pct = if muted { 0 } else { val.clamp(0, 100) };
        if fill_pct > 0 {
            let fill_w = 4.0f64.max(bar_w * (fill_pct as f64 / 100.0));
            rounded_rect_path(cr, bar_x, bar_y, fill_w, 5.0, 2.5);
            let ac = hex_to_rgba(accent, alpha);
            cr.set_source_rgba(ac.0, ac.1, ac.2, ac.3);
            let _ = cr.fill();
        }
        let pct_txt = if muted { "0%".to_string() } else { format!("{val}%") };
        draw_text(cr, &pct_txt, bar_x + bar_w + 6.0, cy, 7.0, hex_to_rgba(FG_DIM_HEX, alpha), None, false, false, false, true);
    }
}

fn draw_user_avatar(
    cr: &Context,
    cx: f64,
    cy: f64,
    size: f64,
    pixbuf: Option<&gdk_pixbuf::Pixbuf>,
    alpha: f64,
) {
    let r = size / 2.0;
    let _ = cr.save();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    cr.clip();
    if let Some(pb) = pixbuf {
        cr.set_source_pixbuf(pb, cx - r, cy - r);
        let _ = cr.paint_with_alpha(alpha);
    } else {
        let bg = hex_to_rgba(PILL_BG_HEX, alpha);
        cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
        let _ = cr.paint();
        draw_centered_glyph(cr, "󰀄", cx, cy, 8.0f64.max(size * 0.45), hex_to_rgba(BLUE_HEX, alpha));
    }
    let _ = cr.restore();

    let _ = cr.save();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    let ring = hex_to_rgba(BLUE_HEX, 0.7 * alpha);
    cr.set_source_rgba(ring.0, ring.1, ring.2, ring.3);
    cr.set_line_width(if size > 20.0 { 1.2 } else { 0.9 });
    let _ = cr.stroke();
    let _ = cr.restore();
}

pub fn draw_user_collapsed(
    cr: &Context,
    user_name: &str,
    avatar_sm: Option<&gdk_pixbuf::Pixbuf>,
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    alpha: f64,
) {
    let cy = py + ph / 2.0;
    draw_user_avatar(cr, px + 16.0, cy, 13.0, avatar_sm, alpha);
    let (tw, _) = draw_text(
        cr,
        user_name,
        px + 28.0,
        cy,
        7.8,
        hex_to_rgba(FG_HEX, alpha),
        Some(40.0f64.max(pw - 46.0)),
        true,
        false,
        false,
        true,
    );
    let dot_x = (px + pw - 13.0).min(px + 28.0 + tw + 8.0);
    let _ = cr.save();
    cr.arc(dot_x, cy, 3.0, 0.0, 2.0 * PI);
    let g = hex_to_rgba(GREEN_HEX, alpha);
    cr.set_source_rgba(g.0, g.1, g.2, g.3);
    let _ = cr.fill();
    let _ = cr.restore();
}

#[allow(clippy::too_many_arguments)]
pub fn draw_user_expanded(
    cr: &Context,
    user_name: &str,
    user_display: &str,
    user_host: &str,
    avatar_lg: Option<&gdk_pixbuf::Pixbuf>,
    bat_info: (Option<i32>, Option<i32>, &str),
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    alpha: f64,
) {
    let cy = py + ph / 2.0;
    let av_size = 48.0;
    let av_cx = px + 16.0 + av_size / 2.0;
    draw_user_avatar(cr, av_cx, cy, av_size, avatar_lg, alpha);

    let dot_x = av_cx + av_size * 0.34;
    let dot_y = cy + av_size * 0.34;
    let _ = cr.save();
    cr.arc(dot_x, dot_y, 5.5, 0.0, 2.0 * PI);
    cr.set_source_rgba(BG_COLOR.0, BG_COLOR.1, BG_COLOR.2, alpha);
    let _ = cr.fill();
    cr.arc(dot_x, dot_y, 3.8, 0.0, 2.0 * PI);
    let g = hex_to_rgba(GREEN_HEX, alpha);
    cr.set_source_rgba(g.0, g.1, g.2, g.3);
    let _ = cr.fill();
    let _ = cr.restore();

    let tx = px + 16.0 + av_size + 14.0;
    let tw = 60.0f64.max((px + pw - 14.0) - tx);
    let top_y = cy - 22.0;

    let hour = Local::now().format("%H").to_string().parse::<u32>().unwrap_or(12);
    let greet = match hour {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=20 => "Good evening",
        _ => "Good night",
    };
    let greeting = format!("{greet}, {user_display}");
    draw_text(cr, &greeting, tx, top_y, 8.8, hex_to_rgba(FG_HEX, alpha), Some(tw), true, false, false, false);
    draw_text(cr, &format!("@{user_name} • {user_host}"), tx, top_y + 16.0, 7.4, hex_to_rgba(BLUE_HEX, alpha), Some(tw), false, false, false, false);

    let (ac, cap, bat_status) = bat_info;
    let up = read_uptime_str();
    let (status_line, status_col) = if let Some(c) = cap {
        let charging = ac == Some(1) || bat_status == "Charging" || bat_status == "Full";
        let ico = if charging { "󰂄" } else if c <= 15 { "󰂃" } else { "󰁹" };
        let col = if charging { GREEN_HEX } else if c <= 15 { RED_HEX } else { FG_DIM_HEX };
        (format!("{ico} {c}% • {up}"), col)
    } else {
        (format!("󰥔 {up}"), MUTED_HEX)
    };
    draw_text(cr, &status_line, tx, top_y + 32.0, 7.2, hex_to_rgba(status_col, alpha), Some(tw), false, false, false, false);
}

pub fn draw_notifs_collapsed(cr: &Context, cnt: usize, px: f64, py: f64, pw: f64, ph: f64, alpha: f64) {
    let cy = py + ph / 2.0;
    let ico_col = if cnt > 0 { BLUE_HEX } else { MUTED_HEX };
    draw_centered_glyph(cr, "󰂚", px + 16.0, cy, 8.8, hex_to_rgba(ico_col, alpha));
    let label = if cnt > 0 { format!("Notifs ({cnt})") } else { "No Notifs".to_string() };
    let txt_col = if cnt > 0 { FG_HEX } else { MUTED_HEX };
    draw_text(
        cr,
        &label,
        px + 28.0,
        cy,
        7.6,
        hex_to_rgba(txt_col, alpha),
        Some(40.0f64.max(pw - 38.0)),
        cnt > 0,
        false,
        false,
        true,
    );
}

pub fn draw_notifs_expanded(
    cr: &Context,
    history: &[NotifHistoryEntry],
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    alpha: f64,
    hover_btn: Option<&str>,
    hit_clear: &mut Option<Rect>,
) {
    let pad_x = 14.0;
    let top_y = py + 12.0;
    let cnt = history.len();
    let hdr = if cnt > 0 { format!("Notifications ({cnt})") } else { "Notifications".to_string() };
    draw_text(cr, &hdr, px + pad_x, top_y, 8.2, hex_to_rgba(FG_HEX, alpha), None, true, false, false, false);

    *hit_clear = None;
    if cnt > 0 {
        let clr_w = 42.0;
        let clr_h = 16.0;
        let clr_x = px + pw - pad_x - clr_w;
        let clr_y = top_y - 1.0;
        *hit_clear = Some(Rect { x1: clr_x, y1: clr_y, x2: clr_x + clr_w, y2: clr_y + clr_h });
        let hov = hover_btn == Some("notifs_clear");
        rounded_rect_path(cr, clr_x, clr_y, clr_w, clr_h, 5.5);
        let fill = hex_to_rgba(RED_HEX, alpha * if hov { 0.28 } else { 0.14 });
        cr.set_source_rgba(fill.0, fill.1, fill.2, fill.3);
        let _ = cr.fill();
        draw_text(cr, "Clear", clr_x + 4.0, clr_y + clr_h / 2.0, 6.8, hex_to_rgba(RED_HEX, alpha), Some(clr_w - 8.0), true, true, false, true);
    }

    if cnt == 0 {
        draw_text(
            cr,
            "No recent notifications",
            px + pad_x,
            py + ph / 2.0 + 6.0,
            7.8,
            hex_to_rgba(MUTED_HEX, alpha),
            Some(pw - 2.0 * pad_x),
            false,
            true,
            true,
            false,
        );
        return;
    }

    let mut row_y = top_y + 22.0;
    let row_h = 26.0;
    let gap = 4.0;
    for item in history.iter().take(3) {
        rounded_rect_path(cr, px + pad_x, row_y, pw - 2.0 * pad_x, row_h, 7.0);
        let bg = hex_to_rgba(PILL_BG_HEX, alpha * 0.85);
        cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
        let _ = cr.fill();

        let cy = row_y + row_h / 2.0;
        draw_centered_glyph(cr, &item.icon, px + pad_x + 12.0, cy, 8.5, hex_to_rgba(&item.accent, alpha));

        let (ts_w, _) = measure_text(cr, &item.time, 6.6, None, false);
        let ts_x = px + pw - pad_x - 8.0 - ts_w;
        draw_text(cr, &item.time, ts_x, cy, 6.6, hex_to_rgba(MUTED_HEX, alpha), None, false, false, false, true);

        let msg = if !item.summary.is_empty() { &item.summary } else { &item.body };
        let title_txt = if !item.app.is_empty() && !msg.is_empty() {
            format!("{}: {}", item.app, msg)
        } else if !msg.is_empty() {
            msg.to_string()
        } else {
            item.app.clone()
        };
        let tx = px + pad_x + 24.0;
        let tw = 40.0f64.max(ts_x - tx - 8.0);
        draw_text(cr, &title_txt, tx, cy, 7.3, hex_to_rgba(FG_HEX, alpha), Some(tw), false, false, false, true);
        row_y += row_h + gap;
    }
}

pub fn draw_clock_collapsed(cr: &Context, px: f64, py: f64, pw: f64, ph: f64, alpha: f64) {
    let cy = py + ph / 2.0;
    let now = Local::now();
    let time_str = now.format("%H:%M").to_string();
    let date_str = now.format("%a, %d %b").to_string();

    draw_centered_glyph(cr, "󰥔", px + 18.0, cy, 8.8, hex_to_rgba(MAGENTA_HEX, alpha));
    let (tw, _) = draw_text(cr, &time_str, px + 30.0, cy, 7.8, hex_to_rgba(FG_HEX, alpha), None, true, false, false, true);
    let dot_x = px + 30.0 + tw + 6.0;
    let (dw, _) = draw_text(cr, "•", dot_x, cy, 7.5, hex_to_rgba(MUTED_HEX, alpha), None, false, false, false, true);
    draw_text(
        cr,
        &date_str,
        dot_x + dw + 6.0,
        cy,
        7.5,
        hex_to_rgba(FG_DIM_HEX, alpha),
        Some(30.0f64.max((px + pw - 10.0) - (dot_x + dw + 6.0))),
        false,
        false,
        false,
        true,
    );
}

pub fn draw_clock_expanded(cr: &Context, px: f64, py: f64, pw: f64, alpha: f64) {
    let now = Local::now();
    let time_str = now.format("%H:%M:%S").to_string();
    let date_str = now.format("%A, %d %B %Y").to_string();
    draw_text(cr, &time_str, px + 12.0, py + 15.0, 17.0, hex_to_rgba(FG_HEX, alpha), Some(pw - 24.0), true, true, false, false);
    draw_text(cr, &date_str, px + 12.0, py + 46.0, 8.0, hex_to_rgba(MAGENTA_HEX, alpha), Some(pw - 24.0), true, true, false, false);
}

pub fn draw_collapsed_media(
    cr: &Context,
    player: &PlayerInfo,
    cava_bars: &[f64; CAVA_BAR_COUNT],
    lyrics_lines: &[(f64, String)],
    pos_sec: f64,
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    alpha: f64,
) {
    let is_playing = player.status == "Playing";
    let (_, accent_hex) = detect_source(player);
    let bar_color = hex_to_rgba(if is_playing { accent_hex } else { MUTED_HEX }, alpha);
    let bars_w = draw_cava_bars(cr, cava_bars, px + 12.0, py + ph / 2.0, 10.0, bar_color, 2.2, 1.8);

    let title = clean_title(&player.title);
    let lyric = if is_playing { get_current_lyric(lyrics_lines, pos_sec) } else { "" };
    let text = if !lyric.is_empty() {
        lyric.to_string()
    } else if !player.artist.is_empty() && !title.to_lowercase().contains(&player.artist.to_lowercase()) {
        format!("{} - {}", title, player.artist)
    } else {
        title
    };
    let text_color = hex_to_rgba(if is_playing { FG_HEX } else { MUTED_HEX }, alpha);
    let text_x = px + 12.0 + bars_w + 8.0;
    draw_text(cr, &text, text_x, py + ph / 2.0, 7.5, text_color, Some((px + pw - 10.0) - text_x), false, false, true, false);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_expanded_media(
    cr: &Context,
    player: &PlayerInfo,
    art_pixbuf: Option<&gdk_pixbuf::Pixbuf>,
    cava_bars: &[f64; CAVA_BAR_COUNT],
    lyrics_lines: &[(f64, String)],
    pos_sec: f64,
    px: f64,
    py: f64,
    pw: f64,
    ph: f64,
    alpha: f64,
    hover_btn: Option<&str>,
    hit_prev: &mut Option<Rect>,
    hit_toggle: &mut Option<Rect>,
    hit_next: &mut Option<Rect>,
    hit_seek: &mut Option<Rect>,
) {
    let is_playing = player.status == "Playing";
    let (_, accent_hex) = detect_source(player);
    let accent_rgba = hex_to_rgba(accent_hex, alpha);

    let pad_x = 14.0;
    let art_x = px + pad_x;
    let art_y = py + 10.0;
    let art_size = 58.0;

    let _ = cr.save();
    rounded_rect_path(cr, art_x, art_y, art_size, art_size, 10.0);
    cr.clip();
    if let Some(pb) = art_pixbuf {
        cr.set_source_pixbuf(pb, art_x, art_y);
        let _ = cr.paint_with_alpha(alpha);
    } else {
        let bg = hex_to_rgba(PILL_BG_HEX, alpha);
        cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
        let _ = cr.paint();
        draw_centered_glyph(cr, "", art_x + art_size / 2.0, art_y + art_size / 2.0, 16.0, accent_rgba);
    }
    let _ = cr.restore();

    let cava_w = 5.0 * 2.4 + 4.0 * 2.2;
    let cava_x = px + pw - pad_x - cava_w;
    let cava_color = hex_to_rgba(if is_playing { accent_hex } else { MUTED_HEX }, alpha);
    draw_cava_bars(cr, cava_bars, cava_x, art_y + 10.0, 14.0, cava_color, 2.4, 2.2);

    let info_x = art_x + art_size + 12.0;
    let info_max_w = 60.0f64.max(cava_x - info_x - 8.0);
    let title = clean_title(&player.title).split_whitespace().collect::<Vec<_>>().join(" ");
    let raw_artist = if !player.artist.is_empty() { &player.artist } else { &player.name };
    let artist = raw_artist.split_whitespace().collect::<Vec<_>>().join(" ");
    draw_text(cr, &title, info_x, art_y, 8.0, hex_to_rgba(FG_HEX, alpha), Some(info_max_w), true, false, false, false);
    draw_text(cr, &artist, info_x, art_y + 15.0, 7.5, hex_to_rgba(FG_DIM_HEX, alpha), Some(info_max_w), false, false, false, false);

    let ctrl_y = art_y + 47.0;
    let ctrl_center_x = info_x + (px + pw - pad_x - info_x) / 2.0;
    let prev_cx = ctrl_center_x - 34.0;
    let toggle_cx = ctrl_center_x;
    let next_cx = ctrl_center_x + 34.0;

    *hit_prev = Some(Rect { x1: prev_cx - 12.0, y1: ctrl_y - 12.0, x2: prev_cx + 12.0, y2: ctrl_y + 12.0 });
    *hit_toggle = Some(Rect { x1: toggle_cx - 12.0, y1: ctrl_y - 12.0, x2: toggle_cx + 12.0, y2: ctrl_y + 12.0 });
    *hit_next = Some(Rect { x1: next_cx - 12.0, y1: ctrl_y - 12.0, x2: next_cx + 12.0, y2: ctrl_y + 12.0 });

    for (btn_name, btn_cx) in [("prev", prev_cx), ("next", next_cx)] {
        if hover_btn == Some(btn_name) {
            let _ = cr.save();
            cr.arc(btn_cx, ctrl_y, 10.5, 0.0, 2.0 * PI);
            let bg = hex_to_rgba(PILL_BG_HEX, alpha);
            cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
            let _ = cr.fill();
            let _ = cr.restore();
        }
    }

    let _ = cr.save();
    cr.arc(toggle_cx, ctrl_y, 11.0, 0.0, 2.0 * PI);
    let fill_alpha = if hover_btn == Some("toggle") { alpha } else { alpha * 0.9 };
    let ac = hex_to_rgba(accent_hex, fill_alpha);
    cr.set_source_rgba(ac.0, ac.1, ac.2, ac.3);
    let _ = cr.fill();
    let _ = cr.restore();

    let prev_col = hex_to_rgba(if hover_btn == Some("prev") { FG_HEX } else { FG_DIM_HEX }, alpha);
    let next_col = hex_to_rgba(if hover_btn == Some("next") { FG_HEX } else { FG_DIM_HEX }, alpha);
    draw_media_icon(cr, "prev", prev_cx, ctrl_y, 9.5, prev_col);
    draw_media_icon(cr, if is_playing { "pause" } else { "play" }, toggle_cx, ctrl_y, 10.0, (BG_COLOR.0, BG_COLOR.1, BG_COLOR.2, alpha));
    draw_media_icon(cr, "next", next_cx, ctrl_y, 9.5, next_col);

    if !lyrics_lines.is_empty() && ph >= 106.0 {
        let lyric = get_current_lyric(lyrics_lines, pos_sec);
        let lyric_cy = art_y + art_size + 14.0;
        let lyric_text = if lyric.is_empty() { "♪" } else { lyric };
        let lyric_color = hex_to_rgba(if lyric.is_empty() { MUTED_HEX } else { FG_HEX }, alpha);
        draw_text(cr, lyric_text, art_x, lyric_cy, 7.5, lyric_color, Some(pw - 2.0 * pad_x), false, true, true, false);
    }

    let pos = (pos_sec * 1_000_000.0) as i64;
    let length = player.length;
    let row_cy = py + ph - 14.0;
    let pos_str = format_time(pos);
    let len_str = if length > 0 { format_time(length) } else { "--:--".to_string() };

    let (pos_w, _) = draw_text(cr, &pos_str, art_x, row_cy, 7.0, hex_to_rgba(FG_DIM_HEX, alpha), None, false, false, true, false);
    let (len_w, _) = measure_text(cr, &len_str, 7.0, None, false);
    let len_x = px + pw - pad_x - len_w;
    draw_text(cr, &len_str, len_x, row_cy, 7.0, hex_to_rgba(MUTED_HEX, alpha), None, false, false, true, false);

    let bar_x = art_x + pos_w + 8.0;
    let bar_w = 40.0f64.max(len_x - bar_x - 8.0);
    let bar_h = if hover_btn == Some("seek") { 5.0 } else { 4.0 };
    let bar_y = row_cy - bar_h / 2.0;
    *hit_seek = Some(Rect { x1: bar_x, y1: row_cy - 8.0, x2: bar_x + bar_w, y2: row_cy + 8.0 });

    rounded_rect_path(cr, bar_x, bar_y, bar_w, bar_h, bar_h / 2.0);
    let bg = hex_to_rgba(PILL_BG_HEX, alpha);
    cr.set_source_rgba(bg.0, bg.1, bg.2, bg.3);
    let _ = cr.fill();

    if length > 0 {
        let ratio = (pos as f64 / length as f64).clamp(0.0, 1.0);
        let fill_w = 4.0f64.max(bar_w * ratio);
        rounded_rect_path(cr, bar_x, bar_y, fill_w, bar_h, bar_h / 2.0);
        cr.set_source_rgba(accent_rgba.0, accent_rgba.1, accent_rgba.2, accent_rgba.3);
        let _ = cr.fill();
    }
}
