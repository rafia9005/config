use std::collections::HashMap;

pub const PID_FILE: &str = "/tmp/dynamic_island_gtk.pid";
pub const POLYBAR_HIDDEN_FILE: &str = "/tmp/polybar_hidden";
pub const POLYBAR_MODE_FILE: &str = "/tmp/polybar_mode";
pub const CAVA_CONF_PATH: &str = "/tmp/polybar-cava-gtk.conf";
pub const ART_CACHE_DIR: &str = "/tmp/island_art_cache";
pub const LYRICS_CACHE_DIR: &str = "/tmp/island_lyrics_cache";
pub const FONT_FAMILY: &str = "JetBrainsMono Nerd Font Propo";

pub const CANVAS_W: i32 = 380;
pub const CANVAS_H: i32 = 132;
pub const BAR_H: f64 = 18.0;

pub const COLLAPSED_W: f64 = 230.0;
pub const COLLAPSED_H: f64 = 18.0;
pub const COLLAPSED_R: f64 = 8.0;

pub const EXPANDED_W: f64 = 344.0;
pub const EXPANDED_H: f64 = 100.0;
pub const EXPANDED_LYRICS_H: f64 = 116.0;
pub const EXPANDED_R: f64 = 16.0;

pub const HUD_W: f64 = 228.0;
pub const HUD_H: f64 = 28.0;
pub const HUD_R: f64 = 12.0;

pub const CLOCK_COLLAPSED_W: f64 = 176.0;
pub const CLOCK_COLLAPSED_H: f64 = 18.0;
pub const CLOCK_COLLAPSED_R: f64 = 8.0;

pub const CLOCK_EXPANDED_W: f64 = 276.0;
pub const CLOCK_EXPANDED_H: f64 = 74.0;
pub const CLOCK_EXPANDED_R: f64 = 16.0;

pub const CTRL_COLLAPSED_W: f64 = 152.0;
pub const CTRL_COLLAPSED_H: f64 = 18.0;
pub const CTRL_COLLAPSED_R: f64 = 8.0;

pub const CTRL_EXPANDED_W: f64 = 324.0;
pub const CTRL_EXPANDED_H: f64 = 116.0;
pub const CTRL_EXPANDED_R: f64 = 16.0;

pub const USER_COLLAPSED_W: f64 = 114.0;
pub const USER_COLLAPSED_H: f64 = 18.0;
pub const USER_COLLAPSED_R: f64 = 8.0;

pub const USER_EXPANDED_W: f64 = 286.0;
pub const USER_EXPANDED_H: f64 = 78.0;
pub const USER_EXPANDED_R: f64 = 16.0;

pub const NOTIFS_COLLAPSED_W: f64 = 136.0;
pub const NOTIFS_COLLAPSED_H: f64 = 18.0;
pub const NOTIFS_COLLAPSED_R: f64 = 8.0;

pub const NOTIFS_EXPANDED_W: f64 = 340.0;
pub const NOTIFS_EXPANDED_H: f64 = 124.0;
pub const NOTIFS_EXPANDED_R: f64 = 16.0;

pub const USB_HUD_W: f64 = 296.0;
pub const USB_HUD_H: f64 = 54.0;
pub const USB_HUD_R: f64 = 14.0;
pub const USB_HUD_DURATION: f64 = 5.5;

pub const NOTIF_EXP_W: f64 = 344.0;
pub const NOTIF_EXP_H: f64 = 88.0;
pub const NOTIF_EXP_R: f64 = 16.0;

pub const NOTIF_DND_W: f64 = 244.0;
pub const NOTIF_DND_H: f64 = 18.0;
pub const NOTIF_DND_R: f64 = 8.0;

pub const SWIPE_COOLDOWN: f64 = 0.28;
pub const HUD_DURATION: f64 = 2.5;
pub const BT_HUD_DURATION: f64 = 4.0;
pub const NOTIF_DURATION: f64 = 5.0;
pub const NOTIF_CRIT_DURATION: f64 = 6.5;
pub const NOTIF_DND_DURATION: f64 = 2.5;
pub const CAVA_BAR_COUNT: usize = 5;

pub const BG_COLOR: (f64, f64, f64, f64) = (0x1a as f64 / 255.0, 0x1b as f64 / 255.0, 0x26 as f64 / 255.0, 1.0);
pub const PILL_BG_HEX: &str = "#24283b";
pub const BORDER_HEX: &str = "#292e42";
pub const FG_HEX: &str = "#c0caf5";
pub const FG_DIM_HEX: &str = "#a9b1d6";
pub const MUTED_HEX: &str = "#565f89";
pub const GREEN_HEX: &str = "#9ece6a";
pub const RED_HEX: &str = "#f7768e";
pub const BLUE_HEX: &str = "#7aa2f7";
pub const MAGENTA_HEX: &str = "#bb9af7";
pub const CYAN_HEX: &str = "#7dcfff";
pub const ORANGE_HEX: &str = "#ff9e64";
pub const YELLOW_HEX: &str = "#e0af68";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Media,
    Clock,
    Controls,
    User,
    Notifs,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x1 && x <= self.x2 && y >= self.y1 && y <= self.y2
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfo {
    pub name: String,
    pub status: String,
    pub title: String,
    pub artist: String,
    pub url: String,
    pub art_url: String,
    pub position: i64,
    pub length: i64,
}

#[derive(Clone, Debug)]
pub struct HudState {
    pub icon: String,
    pub accent: String,
    pub label: String,
    pub pct: Option<i32>,
    pub pct_label: Option<String>,
}

#[derive(Clone, Debug)]
pub struct UsbHud {
    pub disk: String,
    pub part: String,
    pub label: String,
    pub mountpoint: String,
}

#[derive(Clone)]
pub struct NotifItem {
    pub app: String,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    pub urgency: i32,
    pub dnd: bool,
    pub icon: String,
    pub accent: String,
    pub art_path: Option<std::path::PathBuf>,
}

#[derive(Clone, Debug)]
pub struct NotifHistoryEntry {
    pub time: String,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub icon: String,
    pub accent: String,
}

#[derive(Clone, Debug)]
pub struct ControlState {
    pub wifi_on: bool,
    pub wifi_ssid: String,
    pub bt_on: bool,
    pub dnd_on: bool,
    pub caffeine_on: bool,
    pub vol: i32,
    pub vol_muted: bool,
    pub bright: i32,
}

impl Default for ControlState {
    fn default() -> Self {
        Self {
            wifi_on: true,
            wifi_ssid: String::new(),
            bt_on: false,
            dnd_on: false,
            caffeine_on: false,
            vol: 50,
            vol_muted: false,
            bright: 50,
        }
    }
}

#[derive(Clone)]
pub enum IslandEvent {
    Players(Vec<PlayerInfo>),
    ArtLoaded(String, Option<std::path::PathBuf>),
    LyricsLoaded(String, Vec<(f64, String)>),
    CavaFrame([f64; CAVA_BAR_COUNT]),
    Hud {
        icon: String,
        accent: String,
        label: String,
        pct: Option<i32>,
        duration: f64,
        pct_label: Option<String>,
    },
    Usb(UsbHud),
    Notif(NotifItem),
    Fullscreen(bool),
    ControlsState(ControlState),
}

pub fn hex_to_rgba(hex_str: &str, alpha: f64) -> (f64, f64, f64, f64) {
    let h = hex_str.trim_start_matches('#');
    if h.len() < 6 {
        return (1.0, 1.0, 1.0, alpha);
    }
    let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(255) as f64 / 255.0;
    let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(255) as f64 / 255.0;
    let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(255) as f64 / 255.0;
    (r, g, b, alpha)
}

pub fn format_time(usec: i64) -> String {
    let sec = (usec.max(0)) / 1_000_000;
    let hours = sec / 3600;
    let rem = sec % 3600;
    let mins = rem / 60;
    let secs = rem % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

pub fn clean_title(title: &str) -> String {
    let lower = title.to_lowercase();
    for suffix in [" - youtube music", " - youtube"] {
        if lower.ends_with(suffix) {
            return title[..title.len() - suffix.len()].trim().to_string();
        }
    }
    title.trim().to_string()
}

pub fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let replaced = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn notif_style(app_name: &str, urgency: i32) -> (&'static str, &'static str) {
    let app_l = app_name.to_lowercase();
    if urgency == 2 {
        return ("󰀨", RED_HEX);
    }
    if urgency == 0 {
        return ("󰂚", MUTED_HEX);
    }
    if ["discord", "slack", "telegram", "whatsapp", "element", "signal"]
        .iter()
        .any(|k| app_l.contains(k))
    {
        return ("󰭹", MAGENTA_HEX);
    }
    if ["spotify", "ncspot", "music", "rhythmbox"]
        .iter()
        .any(|k| app_l.contains(k))
    {
        return ("󰓇", GREEN_HEX);
    }
    ("󰂚", BLUE_HEX)
}

pub fn detect_source(player: &PlayerInfo) -> (&'static str, &'static str) {
    let name = player.name.to_lowercase();
    let url = player.url.to_lowercase();
    if name.contains("spotify") || name.contains("ncspot") {
        return ("󰓇", GREEN_HEX);
    }
    if url.contains("youtube") || url.contains("youtu.be") || name.contains("youtube") || name.contains("pear") {
        return ("󰗃", RED_HEX);
    }
    if name.contains("firefox") || name.contains("zen") {
        return ("󰈹", ORANGE_HEX);
    }
    if ["chrom", "brave", "edge", "vivaldi", "opera"]
        .iter()
        .any(|b| name.contains(b))
    {
        return ("󰊯", BLUE_HEX);
    }
    if name.contains("mpv") || name.contains("vlc") {
        return ("󰎁", CYAN_HEX);
    }
    ("󰎈", MAGENTA_HEX)
}

pub fn pick_active_player(players: &[PlayerInfo]) -> Option<PlayerInfo> {
    if let Some(p) = players.iter().find(|p| p.status == "Playing" && !p.title.is_empty()) {
        return Some(p.clone());
    }
    if let Some(p) = players.iter().find(|p| p.status == "Paused" && !p.title.is_empty()) {
        return Some(p.clone());
    }
    None
}

pub fn parse_lrc(lrc_text: &str) -> Vec<(f64, String)> {
    let mut entries = Vec::new();
    for raw_line in lrc_text.lines() {
        let mut timestamps = Vec::new();
        let mut rest = raw_line;
        let mut cleaned = String::new();
        while let Some(start) = rest.find('[') {
            cleaned.push_str(&rest[..start]);
            if let Some(end) = rest[start + 1..].find(']') {
                let tag = &rest[start + 1..start + 1 + end];
                if let Some((m_str, s_str)) = tag.split_once(':') {
                    if let (Ok(m), Ok(s)) = (m_str.parse::<f64>(), s_str.parse::<f64>()) {
                        timestamps.push(m * 60.0 + s);
                        rest = &rest[start + 1 + end + 1..];
                        continue;
                    }
                }
                cleaned.push('[');
                cleaned.push_str(tag);
                cleaned.push(']');
                rest = &rest[start + 1 + end + 1..];
            } else {
                cleaned.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
        cleaned.push_str(rest);
        let text = cleaned.trim().to_string();
        for ts in timestamps {
            entries.push((ts, text.clone()));
        }
    }
    entries.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    entries
}

pub fn get_current_lyric(lrc_lines: &[(f64, String)], pos_sec: f64) -> &str {
    if lrc_lines.is_empty() {
        return "";
    }
    let target = pos_sec + 0.25;
    let idx = lrc_lines.partition_point(|item| item.0 <= target);
    if idx == 0 {
        ""
    } else {
        &lrc_lines[idx - 1].1
    }
}

pub fn simple_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub type HitMap = HashMap<&'static str, Rect>;
