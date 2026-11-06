use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use crate::types::*;

const SEP: &str = "\x1f";

pub fn acquire_single_instance() {
    let my_pid = std::process::id();
    if let Ok(old_str) = fs::read_to_string(PID_FILE) {
        if let Ok(old_pid) = old_str.trim().parse::<u32>() {
            if old_pid != my_pid {
                let cmdline_path = format!("/proc/{old_pid}/cmdline");
                if let Ok(bytes) = fs::read(&cmdline_path) {
                    let cmdline = String::from_utf8_lossy(&bytes);
                    if cmdline.contains("dynamic-island") || cmdline.contains("dynamic_island_gtk.py") {
                        unsafe {
                            libc::kill(old_pid as libc::pid_t, libc::SIGTERM);
                        }
                        for _ in 0..15 {
                            if !Path::new(&format!("/proc/{old_pid}")).exists() {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            }
        }
    }
    let _ = fs::write(PID_FILE, my_pid.to_string());
}

pub fn send_signal_to_instance(sig: i32) -> bool {
    if let Ok(s) = fs::read_to_string(PID_FILE) {
        if let Ok(pid) = s.trim().parse::<libc::pid_t>() {
            return unsafe { libc::kill(pid, sig) == 0 };
        }
    }
    false
}

pub fn read_polybar_mode() -> String {
    fs::read_to_string(POLYBAR_MODE_FILE)
        .map(|s| {
            let t = s.trim();
            if t.is_empty() { "top".to_string() } else { t.to_string() }
        })
        .unwrap_or_else(|_| "top".to_string())
}

pub fn is_dnd_paused() -> bool {
    Command::new("dunstctl")
        .arg("is-paused")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("true"))
        .unwrap_or(false)
}

pub fn get_players_metadata() -> Vec<PlayerInfo> {
    let fmt = [
        "{{playerName}}",
        "{{status}}",
        "{{xesam:title}}",
        "{{xesam:artist}}",
        "{{xesam:url}}",
        "{{mpris:artUrl}}",
        "{{position}}",
        "{{mpris:length}}",
    ]
    .join(SEP);

    let out = match Command::new("playerctl")
        .args(["-a", "metadata", "--format", &fmt])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return Vec::new(),
    };

    let text = String::from_utf8_lossy(&out);
    let mut players = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split(SEP).collect();
        if parts.len() < 8 {
            continue;
        }
        let name = parts[0].trim().to_string();
        let status = parts[1].trim().to_string();
        let title = parts[2].trim().to_string();
        let artist = parts[3].trim().to_string();
        let url = parts[4].trim().to_string();
        let art_url = parts[5].trim().to_string();
        let position = parts[6].trim().parse::<i64>().unwrap_or(0);
        let length = parts[7].trim().parse::<i64>().unwrap_or(0);

        if title.is_empty() && status != "Playing" && status != "Paused" {
            continue;
        }
        players.push(PlayerInfo {
            name,
            status,
            title,
            artist,
            url,
            art_url,
            position,
            length,
        });
    }
    players
}

pub fn get_volume_state() -> (Option<i32>, bool) {
    let vol_out = match Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => return (None, false),
    };
    let mut pct = None;
    for tok in vol_out.split_whitespace() {
        if let Some(num) = tok.strip_suffix('%') {
            if let Ok(v) = num.parse::<i32>() {
                pct = Some(v);
                break;
            }
        }
    }
    let muted = Command::new("pactl")
        .args(["get-sink-mute", "@DEFAULT_SINK@"])
        .output()
        .map(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout).to_lowercase().contains("yes")
        })
        .unwrap_or(false);
    (pct, muted)
}

pub fn get_mic_muted() -> Option<bool> {
    let out = Command::new("pactl")
        .args(["get-source-mute", "@DEFAULT_SOURCE@"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_lowercase().contains("yes"))
}

pub fn get_sink_port() -> Option<String> {
    let def_sink = Command::new("pactl")
        .arg("get-default-sink")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let out = Command::new("pactl").args(["list", "sinks"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut in_target = def_sink.is_empty();
    for line in text.lines() {
        let s = line.trim();
        if let Some(name) = s.strip_prefix("Name:") {
            in_target = name.trim() == def_sink;
        } else if in_target {
            if let Some(port) = s.strip_prefix("Active Port:") {
                return Some(port.trim().to_lowercase());
            }
        }
    }
    None
}

pub fn discover_backlight() -> Option<(PathBuf, i32)> {
    let entries = fs::read_dir("/sys/class/backlight").ok()?;
    for entry in entries.flatten() {
        let dir = entry.path();
        let max_s = fs::read_to_string(dir.join("max_brightness")).ok()?;
        let mx = max_s.trim().parse::<i32>().ok()?;
        if mx > 0 {
            return Some((dir.join("brightness"), mx));
        }
    }
    None
}

pub fn read_backlight(path: &Path, max_val: i32) -> Option<i32> {
    let cur = fs::read_to_string(path).ok()?.trim().parse::<i32>().ok()?;
    Some(((cur as f64) * 100.0 / (max_val as f64)).round() as i32)
}

pub fn get_brightness_percent() -> Option<i32> {
    let (p, mx) = discover_backlight()?;
    read_backlight(&p, mx)
}

pub struct PowerPaths {
    pub ac_online: Option<PathBuf>,
    pub bat_cap: Option<PathBuf>,
    pub bat_status: Option<PathBuf>,
}

pub fn discover_power_paths() -> PowerPaths {
    let mut paths = PowerPaths {
        ac_online: None,
        bat_cap: None,
        bat_status: None,
    };
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return paths;
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for dir in dirs {
        let Ok(ptype) = fs::read_to_string(dir.join("type")) else {
            continue;
        };
        match ptype.trim() {
            "Mains" if paths.ac_online.is_none() => {
                let p = dir.join("online");
                if p.exists() {
                    paths.ac_online = Some(p);
                }
            }
            "Battery" if paths.bat_cap.is_none() => {
                let cap = dir.join("capacity");
                if cap.exists() {
                    paths.bat_cap = Some(cap);
                    let st = dir.join("status");
                    if st.exists() {
                        paths.bat_status = Some(st);
                    }
                }
            }
            _ => {}
        }
    }
    paths
}

pub fn read_battery(paths: &PowerPaths) -> (Option<i32>, Option<i32>, String) {
    let ac = paths
        .ac_online
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<i32>().ok());
    let cap = paths
        .bat_cap
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<i32>().ok());
    let status = paths
        .bat_status
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    (ac, cap, status)
}

pub fn get_connected_bt() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(out) = Command::new("bluetoothctl").args(["devices", "Connected"]).output() {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<&str> = line.splitn(3, ' ').collect();
                if parts.len() == 3 && parts[0] == "Device" {
                    set.insert(parts[2].trim().to_string());
                }
            }
        }
    }
    set
}

pub fn ensure_cava_config() {
    let conf = format!(
        "[general]\nbars = {CAVA_BAR_COUNT}\nframerate = 20\nautosens = 1\n\n[output]\nchannels = mono\nmethod = raw\nraw_target = /dev/stdout\ndata_format = ascii\nascii_max_range = 100\nbar_delimiter = 59\n"
    );
    let _ = fs::write(CAVA_CONF_PATH, conf);
}

pub fn url_decode(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn resolve_art_path(art_url: &str) -> Option<PathBuf> {
    let local_path = if let Some(rest) = art_url.strip_prefix("file://") {
        let path_part = rest.split('?').next().unwrap_or(rest);
        PathBuf::from(url_decode(path_part))
    } else if art_url.starts_with("http://") || art_url.starts_with("https://") {
        let _ = fs::create_dir_all(ART_CACHE_DIR);
        let cached = PathBuf::from(format!("{ART_CACHE_DIR}/{}.img", simple_hash(art_url)));
        if !cached.exists() {
            let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).build();
            let resp = agent
                .get(art_url)
                .set("User-Agent", "DynamicIsland/1.0")
                .call()
                .ok()?;
            let mut bytes = Vec::new();
            use std::io::Read;
            resp.into_reader().take(2 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
            fs::write(&cached, &bytes).ok()?;
        }
        cached
    } else {
        PathBuf::from(art_url)
    };

    if local_path.exists() {
        Some(local_path)
    } else {
        None
    }
}

fn clean_lyric_query(title: &str, artist: &str) -> (String, String) {
    let t = clean_title(title);
    let mut out = String::new();
    let mut depth_paren = 0usize;
    let mut depth_brack = 0usize;
    let mut buf = String::new();
    for ch in t.chars() {
        match ch {
            '(' => {
                if depth_paren == 0 && depth_brack == 0 {
                    out.push_str(&buf);
                    buf.clear();
                }
                depth_paren += 1;
                buf.push(ch);
            }
            ')' if depth_paren > 0 => {
                buf.push(ch);
                depth_paren -= 1;
                if depth_paren == 0 && depth_brack == 0 {
                    let low = buf.to_lowercase();
                    if !["official", "lyric", "audio", "video", "visualizer", "hd", "4k", "mv", "feat", "ft."]
                        .iter()
                        .any(|k| low.contains(k))
                    {
                        out.push_str(&buf);
                    }
                    buf.clear();
                }
            }
            '[' => {
                if depth_paren == 0 && depth_brack == 0 {
                    out.push_str(&buf);
                    buf.clear();
                }
                depth_brack += 1;
                buf.push(ch);
            }
            ']' if depth_brack > 0 => {
                buf.push(ch);
                depth_brack -= 1;
                if depth_paren == 0 && depth_brack == 0 {
                    let low = buf.to_lowercase();
                    if !["official", "lyric", "audio", "video", "visualizer", "hd", "4k", "mv", "feat", "ft."]
                        .iter()
                        .any(|k| low.contains(k))
                    {
                        out.push_str(&buf);
                    }
                    buf.clear();
                }
            }
            _ => buf.push(ch),
        }
    }
    out.push_str(&buf);
    let clean_t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean_a = artist.strip_suffix(" - Topic").unwrap_or(artist).trim().to_string();
    (clean_t, clean_a)
}

pub fn fetch_synced_lyrics(title: &str, artist: &str, duration_sec: f64) -> Vec<(f64, String)> {
    let (clean_t, clean_a) = clean_lyric_query(title, artist);
    if clean_t.is_empty() {
        return Vec::new();
    }
    let _ = fs::create_dir_all(LYRICS_CACHE_DIR);
    let key = simple_hash(&format!("{}|{}", clean_t.to_lowercase(), clean_a.to_lowercase()));
    let cache_path = PathBuf::from(format!("{LYRICS_CACHE_DIR}/{key}.lrc"));
    if let Ok(cached) = fs::read_to_string(&cache_path) {
        return if cached == "__NONE__" { Vec::new() } else { parse_lrc(&cached) };
    }

    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).build();
    let mut lrc_raw: Option<String> = None;
    let mut clean_resp = false;

    let mut get_url = format!("https://lrclib.net/api/get?track_name={}", url_encode(&clean_t));
    if !clean_a.is_empty() {
        get_url.push_str(&format!("&artist_name={}", url_encode(&clean_a)));
    }
    if duration_sec > 0.0 {
        get_url.push_str(&format!("&duration={}", duration_sec.round() as i64));
    }

    match agent.get(&get_url).set("User-Agent", "DynamicIsland/1.0").call() {
        Ok(resp) => {
            clean_resp = true;
            if let Ok(body_str) = resp.into_string() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body_str) {
                    if let Some(s) = val.get("syncedLyrics").and_then(|v| v.as_str()) {
                        if !s.is_empty() {
                            lrc_raw = Some(s.to_string());
                        }
                    }
                }
            }
        }
        Err(ureq::Error::Status(404, _)) => clean_resp = true,
        Err(_) => return Vec::new(),
    }

    if lrc_raw.is_none() {
        let q = format!("{clean_t} {clean_a}").trim().to_string();
        let search_url = format!("https://lrclib.net/api/search?q={}", url_encode(&q));
        match agent.get(&search_url).set("User-Agent", "DynamicIsland/1.0").call() {
            Ok(resp) => {
                clean_resp = true;
                if let Ok(body_str) = resp.into_string() {
                    if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(&body_str) {
                    let mut best: Option<(f64, String)> = None;
                    for item in arr {
                        if let Some(s) = item.get("syncedLyrics").and_then(|v| v.as_str()) {
                            if s.is_empty() {
                                continue;
                            }
                            let dur = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(duration_sec);
                            let diff = if duration_sec > 0.0 { (dur - duration_sec).abs() } else { 0.0 };
                            if best.as_ref().map(|b| diff < b.0).unwrap_or(true) {
                                best = Some((diff, s.to_string()));
                            }
                        }
                    }
                    if let Some((_, s)) = best {
                        lrc_raw = Some(s);
                    }
                    }
                }
            }
            Err(ureq::Error::Status(404, _)) => clean_resp = true,
            Err(_) => {
                if !clean_resp {
                    return Vec::new();
                }
            }
        }
    }

    if let Some(raw) = lrc_raw {
        let _ = fs::write(&cache_path, &raw);
        parse_lrc(&raw)
    } else {
        if clean_resp {
            let _ = fs::write(&cache_path, "__NONE__");
        }
        Vec::new()
    }
}

pub fn load_user_info() -> (String, String, String) {
    let user_name = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
    let mut display = user_name.clone();
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if !pw.is_null() && !(*pw).pw_gecos.is_null() {
            let gecos = std::ffi::CStr::from_ptr((*pw).pw_gecos).to_string_lossy();
            let first = gecos.split(',').next().unwrap_or("").trim();
            if !first.is_empty() {
                display = first.to_string();
            }
        }
    }
    let mut host_buf = [0i8; 128];
    let host = unsafe {
        if libc::gethostname(host_buf.as_mut_ptr(), host_buf.len()) == 0 {
            std::ffi::CStr::from_ptr(host_buf.as_ptr()).to_string_lossy().to_string()
        } else {
            "arch".to_string()
        }
    };
    (user_name, display, host)
}

pub fn read_uptime_str() -> String {
    if let Ok(s) = fs::read_to_string("/proc/uptime") {
        if let Some(sec_f) = s.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()) {
            let mins_total = (sec_f as u64) / 60;
            let hours_total = mins_total / 60;
            let rem_m = mins_total % 60;
            let days = hours_total / 24;
            let rem_h = hours_total % 24;
            if days > 0 {
                return format!("up {days}d {rem_h}h");
            }
            if rem_h > 0 {
                return format!("up {rem_h}h {rem_m}m");
            }
            return format!("up {rem_m}m");
        }
    }
    "bspwm".to_string()
}

pub fn expand_tilde(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
}

pub fn find_avatar_path() -> Option<PathBuf> {
    let candidates = [
        "~/.config/polybar/avatar.png",
        "~/.config/polybar/avatar.jpg",
        "~/.config/polybar/avatar.jpeg",
        "~/.config/polybar/avatar.webp",
        "~/.face",
        "~/.face.icon",
    ];
    for c in candidates {
        let p = expand_tilde(c);
        if p.is_file() {
            return Some(p);
        }
    }
    let poly_dir = expand_tilde("~/.config/polybar");
    if let Ok(entries) = fs::read_dir(poly_dir) {
        let mut matches: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("avatar."))
                        .unwrap_or(false)
            })
            .collect();
        matches.sort();
        if let Some(first) = matches.into_iter().next() {
            return Some(first);
        }
    }
    None
}

pub fn load_avatar_pixbufs(
    prev_path: &Option<PathBuf>,
    prev_mtime: Option<SystemTime>,
) -> Option<(PathBuf, SystemTime, gdk_pixbuf::Pixbuf, gdk_pixbuf::Pixbuf)> {
    let path = find_avatar_path()?;
    let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    if prev_path.as_ref() == Some(&path) && prev_mtime == Some(mtime) {
        return None;
    }
    let pb = gdk_pixbuf::Pixbuf::from_file(&path).ok()?;
    let w = pb.width();
    let h = pb.height();
    let side = w.min(h);
    let sq = if w != h {
        pb.new_subpixbuf((w - side) / 2, (h - side) / 2, side, side)
    } else {
        pb
    };
    let sm = sq.scale_simple(14, 14, gdk_pixbuf::InterpType::Bilinear)?;
    let lg = sq.scale_simple(48, 48, gdk_pixbuf::InterpType::Bilinear)?;
    Some((path, mtime, sm, lg))
}

pub fn query_controls_state(caffeine_on: bool) -> ControlState {
    let mut wifi_on = true;
    let mut wifi_ssid = String::new();
    if let Ok(out) = Command::new("nmcli").args(["radio", "wifi"]).output() {
        wifi_on = String::from_utf8_lossy(&out.stdout).to_lowercase().contains("enabled");
        if wifi_on {
            if let Ok(out2) = Command::new("nmcli")
                .args(["-t", "-f", "active,ssid", "dev", "wifi"])
                .output()
            {
                for ln in String::from_utf8_lossy(&out2.stdout).lines() {
                    if let Some(ssid) = ln.strip_prefix("yes:") {
                        wifi_ssid = ssid.trim().to_string();
                        break;
                    }
                }
            }
        }
    }

    let bt_on = Command::new("bluetoothctl")
        .arg("show")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("powered: yes"))
        .unwrap_or(false);

    let dnd_on = is_dnd_paused();
    let (vol, vol_muted) = get_volume_state();
    let bright = get_brightness_percent();

    ControlState {
        wifi_on,
        wifi_ssid,
        bt_on,
        dnd_on,
        caffeine_on,
        vol: vol.unwrap_or(0),
        vol_muted,
        bright: bright.unwrap_or(50),
    }
}

pub fn run_detached(prog: &str, args: &[&str]) {
    let _ = Command::new(prog)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
