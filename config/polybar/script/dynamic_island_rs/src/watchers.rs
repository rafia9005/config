use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dbus::arg::{RefArg, Variant};
use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
use dbus::blocking::Connection;
use dbus::channel::MatchingReceiver;
use dbus::message::MatchRule;

use crate::sys_helpers::*;
use crate::types::*;

pub fn start_all_watchers(
    tx: glib::Sender<IslandEvent>,
    cava_ctrl: Arc<(Mutex<bool>, Condvar)>,
) {
    let tx1 = tx.clone();
    thread::spawn(move || watch_playerctl(tx1));

    let tx2 = tx.clone();
    thread::spawn(move || watch_cava(tx2, cava_ctrl));

    let tx3 = tx.clone();
    thread::spawn(move || watch_pulseaudio(tx3));

    let tx4 = tx.clone();
    thread::spawn(move || watch_brightness(tx4));

    let tx5 = tx.clone();
    thread::spawn(move || watch_bluetooth(tx5));

    let tx6 = tx.clone();
    thread::spawn(move || watch_battery(tx6));

    let tx7 = tx.clone();
    thread::spawn(move || watch_usb(tx7));

    let tx8 = tx.clone();
    thread::spawn(move || watch_fullscreen(tx8));

    let tx9 = tx;
    thread::spawn(move || watch_dbus_notifications(tx9));
}

fn players_sig(players: &[PlayerInfo]) -> Vec<(String, String, String, String, String, String, i64)> {
    players
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                p.status.clone(),
                p.title.clone(),
                p.artist.clone(),
                p.url.clone(),
                p.art_url.clone(),
                p.length,
            )
        })
        .collect()
}

fn watch_playerctl(tx: glib::Sender<IslandEvent>) {
    let tx_poll = tx.clone();
    thread::spawn(move || {
        let mut last_sig = None;
        let mut last_pos_sync = Instant::now() - Duration::from_secs(10);
        loop {
            let players = get_players_metadata();
            let sig = players_sig(&players);
            let has_playing = players.iter().any(|p| p.status == "Playing");
            if last_sig.as_ref() != Some(&sig)
                || (has_playing && last_pos_sync.elapsed() >= Duration::from_secs(4))
            {
                last_sig = Some(sig);
                last_pos_sync = Instant::now();
                let _ = tx_poll.send(IslandEvent::Players(players));
            }
            thread::sleep(Duration::from_millis(if has_playing { 2500 } else { 5000 }));
        }
    });

    loop {
        if let Ok(mut child) = Command::new("playerctl")
            .args(["-a", "metadata", "--follow", "--format", "{{status}}{{xesam:title}}"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for _ in reader.lines().map_while(Result::ok) {
                    let players = get_players_metadata();
                    let _ = tx.send(IslandEvent::Players(players));
                }
            }
            let _ = child.wait();
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn watch_cava(tx: glib::Sender<IslandEvent>, cava_ctrl: Arc<(Mutex<bool>, Condvar)>) {
    let (lock, cvar) = &*cava_ctrl;
    loop {
        {
            let mut want = lock.lock().unwrap();
            while !*want {
                want = cvar.wait(want).unwrap();
            }
        }

        ensure_cava_config();
        if let Ok(mut child) = Command::new("cava")
            .args(["-p", CAVA_CONF_PATH])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if !*lock.lock().unwrap() {
                        break;
                    }
                    let vals: Vec<f64> = line
                        .trim()
                        .split(';')
                        .filter_map(|v| v.parse::<i32>().ok())
                        .take(CAVA_BAR_COUNT)
                        .map(|v| (v as f64 / 100.0).clamp(0.12, 1.0))
                        .collect();
                    if vals.len() >= CAVA_BAR_COUNT {
                        let mut arr = [0.12; CAVA_BAR_COUNT];
                        arr.copy_from_slice(&vals[..CAVA_BAR_COUNT]);
                        let _ = tx.send(IslandEvent::CavaFrame(arr));
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.send(IslandEvent::CavaFrame([0.12; CAVA_BAR_COUNT]));
        } else {
            thread::sleep(Duration::from_secs(1));
        }
    }
}

fn send_hud(
    tx: &glib::Sender<IslandEvent>,
    icon: &str,
    accent: &str,
    label: &str,
    pct: Option<i32>,
    duration: f64,
    pct_label: Option<&str>,
) {
    let _ = tx.send(IslandEvent::Hud {
        icon: icon.to_string(),
        accent: accent.to_string(),
        label: label.to_string(),
        pct,
        duration,
        pct_label: pct_label.map(|s| s.to_string()),
    });
}

fn watch_pulseaudio(tx: glib::Sender<IslandEvent>) {
    let (mut last_vol, mut last_muted) = get_volume_state();
    let mut last_mic_muted = get_mic_muted();
    let mut last_port = get_sink_port();

    loop {
        if let Ok(mut child) = Command::new("pactl")
            .arg("subscribe")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    let low = line.to_lowercase();
                    let is_sink = low.contains("on sink ");
                    let is_card = low.contains("on card ");
                    if is_sink || is_card {
                        if let Some(port) = get_sink_port() {
                            if last_port.as_deref() != Some(port.as_str()) {
                                last_port = Some(port.clone());
                                let (v_now, m_now) = get_volume_state();
                                if v_now.is_some() {
                                    last_vol = v_now;
                                    last_muted = m_now;
                                }
                                if port.contains("headphone") || port.contains("headset") {
                                    send_hud(&tx, "󰋋", CYAN_HEX, "Headphones Connected", None, HUD_DURATION, None);
                                } else if port.contains("speaker") {
                                    send_hud(&tx, "󰓃", MAGENTA_HEX, "Speakers Active", None, HUD_DURATION, None);
                                } else if port.contains("hdmi") {
                                    send_hud(&tx, "󰡁", BLUE_HEX, "HDMI Audio", None, HUD_DURATION, None);
                                }
                                continue;
                            }
                        }
                    }
                    if is_sink {
                        let (vol, muted) = get_volume_state();
                        if let Some(v) = vol {
                            if vol != last_vol || muted != last_muted {
                                last_vol = vol;
                                last_muted = muted;
                                if muted {
                                    send_hud(&tx, "", RED_HEX, "Muted", None, HUD_DURATION, None);
                                } else {
                                    let icon = if v < 33 { "" } else if v < 66 { "" } else { "" };
                                    send_hud(&tx, icon, MAGENTA_HEX, &format!("{v}%"), Some(v), HUD_DURATION, None);
                                }
                            }
                        }
                    } else if low.contains("on source ") {
                        if let Some(mic_muted) = get_mic_muted() {
                            if Some(mic_muted) != last_mic_muted {
                                last_mic_muted = Some(mic_muted);
                                if mic_muted {
                                    send_hud(&tx, "󰍭", RED_HEX, "Mic Muted", None, HUD_DURATION, None);
                                } else {
                                    send_hud(&tx, "󰍬", GREEN_HEX, "Mic Active", None, HUD_DURATION, None);
                                }
                            }
                        }
                    }
                }
            }
            let _ = child.wait();
        }
        thread::sleep(Duration::from_secs(3));
    }
}

fn watch_brightness(tx: glib::Sender<IslandEvent>) {
    let mut cached = discover_backlight();
    let mut last_val = cached.as_ref().and_then(|(p, mx)| read_backlight(p, *mx));
    loop {
        thread::sleep(Duration::from_millis(400));
        if cached.is_none() {
            cached = discover_backlight();
        }
        let cur = if let Some((ref p, mx)) = cached {
            let v = read_backlight(p, mx);
            if v.is_none() {
                cached = None;
            }
            v
        } else {
            None
        };
        if let Some(c) = cur {
            if Some(c) != last_val {
                last_val = Some(c);
                let icon = if c < 35 { "󰃞" } else if c < 70 { "󰃟" } else { "󰃠" };
                send_hud(&tx, icon, YELLOW_HEX, &format!("{c}%"), Some(c), HUD_DURATION, None);
            }
        }
    }
}

fn watch_bluetooth(tx: glib::Sender<IslandEvent>) {
    if let Ok(conn) = Connection::new_system() {
        let rule = MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged");
        let tx_bt = tx.clone();
        if conn
            .add_match(rule, move |_: (), c: &Connection, msg| {
                let path = msg.path().map(|p| p.to_string()).unwrap_or_default();
                let mut iter = msg.iter_init();
                let iface: String = iter.read().unwrap_or_default();
                if iface != "org.bluez.Device1" {
                    return true;
                }
                if let Ok(changed) = iter.read::<dbus::arg::PropMap>() {
                    if let Some(Variant(val)) = changed.get("Connected") {
                        if val.as_u64() == Some(1) {
                            let mut dev_name = "Bluetooth Device".to_string();
                            if !path.is_empty() {
                                let proxy = c.with_proxy("org.bluez", &path, Duration::from_millis(500));
                                if let Ok(alias) = proxy.get::<String>("org.bluez.Device1", "Alias") {
                                    dev_name = alias;
                                }
                            }
                            send_hud(&tx_bt, "󰂯", CYAN_HEX, &format!("Connected: {dev_name}"), None, BT_HUD_DURATION, None);
                        }
                    }
                }
                true
            })
            .is_ok()
        {
            loop {
                let _ = conn.process(Duration::from_millis(1000));
            }
        }
    }

    let mut last_bt = get_connected_bt();
    loop {
        thread::sleep(Duration::from_secs(5));
        let cur_bt = get_connected_bt();
        let mut newly: Vec<String> = cur_bt.difference(&last_bt).cloned().collect();
        last_bt = cur_bt;
        if !newly.is_empty() {
            newly.sort();
            send_hud(&tx, "󰂯", CYAN_HEX, &format!("Connected: {}", newly[0]), None, BT_HUD_DURATION, None);
        }
    }
}

fn watch_battery(tx: glib::Sender<IslandEvent>) {
    let paths = discover_power_paths();
    let (mut last_ac, mut last_cap, mut last_status) = read_battery(&paths);
    let mut low_alerted = last_cap.map(|c| c <= 15).unwrap_or(false) && last_status == "Discharging";
    let mut full_alerted = last_cap.map(|c| c >= 100).unwrap_or(false)
        && (last_ac == Some(1) || last_status == "Charging" || last_status == "Full");

    loop {
        thread::sleep(Duration::from_secs(5));
        let (ac, cap, status) = read_battery(&paths);
        let Some(c) = cap else { continue };

        let plugged = (last_ac == Some(0) && ac == Some(1))
            || (last_status == "Discharging" && (status == "Charging" || status == "Full"));
        let unplugged = (last_ac == Some(1) && ac == Some(0))
            || ((last_status == "Charging" || last_status == "Full") && status == "Discharging");

        if plugged {
            low_alerted = false;
            send_hud(&tx, "󰂄", GREEN_HEX, &format!("Charging {c}%"), Some(c), 3.0, Some(&format!("{c}%")));
        } else if unplugged {
            full_alerted = false;
            send_hud(&tx, "󰁾", YELLOW_HEX, &format!("Battery {c}%"), Some(c), 2.5, Some(&format!("{c}%")));
        } else if status == "Discharging" && c <= 15 && !low_alerted {
            low_alerted = true;
            send_hud(&tx, "󰂃", RED_HEX, &format!("Low {c}%"), Some(c), 4.0, Some(&format!("Low {c}%")));
        } else if (ac == Some(1) || status == "Charging" || status == "Full") && (c >= 100 || status == "Full") && !full_alerted {
            full_alerted = true;
            send_hud(&tx, "󰁹", GREEN_HEX, "Battery Full", Some(100), 4.0, Some("Full"));
        } else if c > 20 || ac == Some(1) {
            low_alerted = false;
            if c < 98 {
                full_alerted = false;
            }
        }

        last_ac = ac;
        last_cap = cap;
        last_status = status;
    }
}

fn list_usb_disks() -> HashSet<String> {
    let mut found = HashSet::new();
    let Ok(entries) = fs::read_dir("/sys/block") else {
        return found;
    };
    for entry in entries.flatten() {
        let dev = entry.file_name().to_string_lossy().to_string();
        if !(dev.starts_with("sd") || dev.starts_with("mmcblk")) {
            continue;
        }
        let rem_path = format!("/sys/block/{dev}/removable");
        if let Ok(rem) = fs::read_to_string(&rem_path) {
            if rem.trim() == "1" {
                found.insert(dev);
                continue;
            }
        }
        if let Ok(real) = fs::canonicalize(format!("/sys/block/{dev}")) {
            if real.to_string_lossy().to_lowercase().contains("usb") {
                found.insert(dev);
            }
        }
    }
    found
}

fn watch_usb(tx: glib::Sender<IslandEvent>) {
    let mut known = list_usb_disks();
    loop {
        thread::sleep(Duration::from_secs(3));
        let current = list_usb_disks();
        let mut added: Vec<String> = current.difference(&known).cloned().collect();
        added.sort();
        known = current;
        for disk in added {
            thread::sleep(Duration::from_millis(1200));
            let mut part = disk.clone();
            let mut label = disk.to_uppercase();
            let mut mountpoint = String::new();
            if let Ok(out) = Command::new("lsblk")
                .args(["-J", "-o", "NAME,LABEL,MOUNTPOINT,TYPE", &format!("/dev/{disk}")])
                .output()
            {
                if out.status.success() {
                    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                        if let Some(devs) = json.get("blockdevices").and_then(|v| v.as_array()) {
                            let mut candidates: Vec<&serde_json::Value> = Vec::new();
                            for node in devs {
                                if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
                                    if !children.is_empty() {
                                        candidates.extend(children.iter());
                                        continue;
                                    }
                                }
                                candidates.push(node);
                            }
                            if let Some(picked) = candidates
                                .iter()
                                .find(|c| c.get("mountpoint").and_then(|m| m.as_str()).map(|s| !s.is_empty()).unwrap_or(false))
                                .or_else(|| candidates.first())
                            {
                                if let Some(n) = picked.get("name").and_then(|v| v.as_str()) {
                                    part = n.to_string();
                                }
                                label = picked
                                    .get("label")
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.is_empty())
                                    .or_else(|| picked.get("name").and_then(|v| v.as_str()))
                                    .unwrap_or(&label)
                                    .to_string();
                                if let Some(mp) = picked.get("mountpoint").and_then(|v| v.as_str()) {
                                    mountpoint = mp.to_string();
                                }
                            }
                        }
                    }
                }
            }
            let _ = tx.send(IslandEvent::Usb(UsbHud {
                disk,
                part,
                label,
                mountpoint,
            }));
        }
    }
}

fn query_fullscreen() -> bool {
    Command::new("bspc")
        .args(["query", "-N", "-n", "focused.fullscreen"])
        .output()
        .map(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
        .unwrap_or(false)
}

fn watch_fullscreen(tx: glib::Sender<IslandEvent>) {
    let mut last_fs = query_fullscreen();
    let _ = tx.send(IslandEvent::Fullscreen(last_fs));
    loop {
        if let Ok(mut child) = Command::new("bspc")
            .args(["subscribe", "node_state", "node_focus", "desktop_focus"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for _ in reader.lines().map_while(Result::ok) {
                    let is_fs = query_fullscreen();
                    if is_fs != last_fs {
                        last_fs = is_fs;
                        let _ = tx.send(IslandEvent::Fullscreen(is_fs));
                    }
                }
            }
            let _ = child.wait();
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn watch_dbus_notifications(tx: glib::Sender<IslandEvent>) {
    loop {
        let Ok(conn) = Connection::new_session() else {
            thread::sleep(Duration::from_secs(2));
            continue;
        };
        let match_str = "type='method_call',interface='org.freedesktop.Notifications',member='Notify'";
        let mon_proxy = conn.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(2));
        let mon_res: Result<(), _> = mon_proxy.method_call(
            "org.freedesktop.DBus.Monitoring",
            "BecomeMonitor",
            (vec![match_str], 0u32),
        );
        if mon_res.is_err() {
            let eaves = format!("eavesdrop='true',{match_str}");
            let _: Result<(), _> = mon_proxy.method_call("org.freedesktop.DBus", "AddMatch", (eaves,));
        }

        let tx_n = tx.clone();
        conn.start_receive(
            MatchRule::new(),
            Box::new(move |msg, _| {
                let is_notify = msg
                    .interface()
                    .map(|s| &*s == "org.freedesktop.Notifications")
                    .unwrap_or(false)
                    && msg.member().map(|s| &*s == "Notify").unwrap_or(false);
                if !is_notify {
                    return true;
                }
                let mut iter = msg.iter_init();
                let app_name = strip_markup(&iter.read::<String>().unwrap_or_default());
                let _replaces_id = iter.read::<u32>().unwrap_or(0);
                let app_icon = iter.read::<String>().unwrap_or_default().trim().to_string();
                let summary = strip_markup(&iter.read::<String>().unwrap_or_default());
                let body = strip_markup(&iter.read::<String>().unwrap_or_default());
                if summary.is_empty() && body.is_empty() {
                    return true;
                }
                let _actions = iter.read::<Vec<String>>().unwrap_or_default();
                let mut urgency = 1i32;
                if let Ok(hints) = iter.read::<dbus::arg::PropMap>() {
                    if let Some(u_var) = hints.get("urgency") {
                        if let Some(u) = u_var.as_u64().or_else(|| u_var.as_i64().map(|x| x as u64)) {
                            urgency = u as i32;
                        }
                    }
                }
                let tx_prep = tx_n.clone();
                thread::spawn(move || {
                    let dnd = is_dnd_paused();
                    let mut art_path = None;
                    if !dnd && !app_icon.is_empty() {
                        let local_path = if let Some(rest) = app_icon.strip_prefix("file://") {
                            Some(PathBuf::from(url_decode(rest)))
                        } else if PathBuf::from(&app_icon).exists() {
                            Some(PathBuf::from(&app_icon))
                        } else {
                            None
                        };
                        if let Some(lp) = local_path {
                            art_path = Some(lp);
                        }
                    }
                    let (icon, accent) = notif_style(&app_name, urgency);
                    let _ = tx_prep.send(IslandEvent::Notif(NotifItem {
                        app: app_name,
                        app_icon,
                        summary,
                        body,
                        urgency,
                        dnd,
                        icon: icon.to_string(),
                        accent: accent.to_string(),
                        art_path,
                    }));
                });
                true
            }),
        );

        while conn.process(Duration::from_millis(1000)).is_ok() {}
        thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_dbus_monitor() {
        let conn = Connection::new_session().expect("new_session");
        let match_str = "type='method_call',interface='org.freedesktop.Notifications',member='Notify'";
        let mon_proxy = conn.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(2));
        let mon_res: Result<(), _> = mon_proxy.method_call(
            "org.freedesktop.DBus.Monitoring",
            "BecomeMonitor",
            (vec![match_str], 0u32),
        );
        eprintln!("BecomeMonitor res: {:?}", mon_res);

        let got = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let got_c = got.clone();
        conn.start_receive(
            MatchRule::new(),
            Box::new(move |msg, _| {
                eprintln!("MSG: type={:?} iface={:?} member={:?} len={}", msg.msg_type(), msg.interface(), msg.member(), msg.get_items().len());
                if msg.interface().map(|s| &*s == "org.freedesktop.Notifications").unwrap_or(false)
                    && msg.member().map(|s| &*s == "Notify").unwrap_or(false)
                {
                    got_c.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                true
            }),
        );

        thread::spawn(|| {
            thread::sleep(Duration::from_millis(300));
            let _ = Command::new("notify-send").args(["Test", "Body"]).status();
        });

        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            let r = conn.process(Duration::from_millis(200));
            if let Err(e) = r {
                eprintln!("process err: {:?}", e);
                break;
            }
            if got.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
        }
        eprintln!("got={}", got.load(std::sync::atomic::Ordering::SeqCst));
        assert!(got.load(std::sync::atomic::Ordering::SeqCst));
    }
}
