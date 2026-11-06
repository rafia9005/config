mod draw;
mod sys_helpers;
mod types;
mod watchers;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use chrono::Local;
use gdk::prelude::*;
use gtk::prelude::*;

use crate::draw::*;
use crate::sys_helpers::*;
use crate::types::*;
use crate::watchers::start_all_watchers;

struct IslandState {
    window: gtk::Window,
    drawing_area: gtk::DrawingArea,
    tx: glib::Sender<IslandEvent>,
    cava_ctrl: Arc<(Mutex<bool>, Condvar)>,

    players: Vec<PlayerInfo>,
    active_player: Option<PlayerInfo>,
    fullscreen: bool,
    hovered: bool,
    hover_btn: Option<String>,
    leave_timer_id: Option<glib::SourceId>,
    anim_timer_id: Option<glib::SourceId>,
    clock_timer_id: Option<glib::SourceId>,
    lyric_timer_id: Option<glib::SourceId>,

    page: Page,
    clock_pinned: bool,
    last_swipe_time: Instant,
    drag_active: bool,
    drag_start_x: f64,
    drag_start_y: f64,
    drag_triggered: bool,
    drag_ignore: bool,

    cur_w: f64,
    cur_h: f64,
    cur_r: f64,
    tgt_w: f64,
    tgt_h: f64,
    tgt_r: f64,
    expand_t: f64,
    tgt_expand: f64,
    island_alpha: f64,
    tgt_alpha: f64,
    closing: bool,

    polybar_hidden: bool,
    polybar_mode: String,
    last_input_state: Option<(bool, (i32, i32, i32, i32))>,
    last_anim_time: Instant,
    anim_interval_ms: u32,
    last_clock_str: String,

    hud: Option<HudState>,
    hud_until: Instant,
    hud_timer_id: Option<glib::SourceId>,

    usb_hud: Option<UsbHud>,
    usb_until: Instant,
    usb_timer_id: Option<glib::SourceId>,
    usb_hovered: bool,
    usb_hits: HitMap,

    notif: Option<NotifItem>,
    notif_pixbuf: Option<gdk_pixbuf::Pixbuf>,
    notif_until: Instant,
    notif_duration: f64,
    notif_timer_id: Option<glib::SourceId>,
    notif_hovered: bool,
    notif_history: Vec<NotifHistoryEntry>,
    hit_notifs_clear: Option<Rect>,

    cava_want: bool,
    cava_targets: [f64; CAVA_BAR_COUNT],
    cava_bars: [f64; CAVA_BAR_COUNT],

    art_url_loaded: String,
    art_loading_url: String,
    art_pixbuf: Option<gdk_pixbuf::Pixbuf>,

    lyrics_key: String,
    lyrics_loading_key: String,
    lyrics_lines: Vec<(f64, String)>,
    pos_sync_time: Instant,

    caffeine_on: bool,
    ctrl_state: ControlState,
    ctrl_hits: HitMap,

    user_name: String,
    user_display: String,
    user_host: String,
    user_avatar_path: Option<PathBuf>,
    user_avatar_mtime: Option<SystemTime>,
    user_avatar_sm: Option<gdk_pixbuf::Pixbuf>,
    user_avatar_lg: Option<gdk_pixbuf::Pixbuf>,
    bat_paths: PowerPaths,

    hit_prev: Option<Rect>,
    hit_toggle: Option<Rect>,
    hit_next: Option<Rect>,
    hit_seek: Option<Rect>,
}

impl IslandState {
    fn is_bottom(&self) -> bool {
        self.polybar_mode == "bottom"
    }

    fn position_window(&self) {
        let Some(display) = gdk::Display::default() else { return };
        let Some(mon) = display.primary_monitor().or_else(|| display.monitor(0)) else { return };
        let geo = mon.geometry();
        let x = geo.x() + (geo.width() - CANVAS_W) / 2;
        let y = if self.is_bottom() {
            geo.y() + geo.height() - CANVAS_H
        } else {
            geo.y()
        };
        self.window.move_(x, y);
    }

    fn current_pill_rect(&self) -> (f64, f64, f64, f64) {
        let pill_x = (CANVAS_W as f64 - self.cur_w) / 2.0;
        let pill_y = if self.is_bottom() {
            CANVAS_H as f64 - self.cur_h
        } else {
            0.0
        };
        (pill_x, pill_y, self.cur_w, self.cur_h)
    }

    fn raise_window(&self) {
        if let Some(gdk_win) = self.window.window() {
            gdk_win.raise();
        }
    }

    fn update_input_shape(&mut self) {
        let Some(gdk_win) = self.window.window() else { return };
        let visible = self.window.get_visible();
        if !visible {
            let st = (false, (0, 0, 0, 0));
            if self.last_input_state == Some(st) {
                return;
            }
            self.last_input_state = Some(st);
            let empty = cairo::Region::create();
            gdk_win.input_shape_combine_region(&empty, 0, 0);
            return;
        }
        let (px, py, pw, ph) = self.current_pill_rect();
        let rect_tuple = (
            px as i32,
            py as i32,
            1.max(pw.round() as i32),
            1.max(ph.round() as i32),
        );
        let st = (true, rect_tuple);
        if self.last_input_state == Some(st) {
            return;
        }
        self.last_input_state = Some(st);
        let rect = cairo::RectangleInt::new(rect_tuple.0, rect_tuple.1, rect_tuple.2, rect_tuple.3);
        let region = cairo::Region::create_rectangle(&rect);
        gdk_win.input_shape_combine_region(&region, 0, 0);
    }

    fn effective_position_sec(&self) -> f64 {
        let Some(ref player) = self.active_player else { return 0.0 };
        let mut pos_sec = player.position as f64 / 1_000_000.0;
        if player.status == "Playing" {
            pos_sec += self.pos_sync_time.elapsed().as_secs_f64();
            if player.length > 0 {
                pos_sec = pos_sec.min(player.length as f64 / 1_000_000.0);
            }
        }
        pos_sec.max(0.0)
    }

    fn has_active_hud(&self) -> bool {
        self.hud.is_some() && Instant::now() < self.hud_until
    }

    fn has_active_usb(&self) -> bool {
        self.usb_hud.is_some() && (self.usb_hovered || Instant::now() < self.usb_until)
    }

    fn has_active_notif(&self) -> bool {
        self.notif.is_some() && (self.notif_hovered || Instant::now() < self.notif_until)
    }

    fn refresh_user_avatar(&mut self) {
        if let Some((path, mtime, sm, lg)) = load_avatar_pixbufs(&self.user_avatar_path, self.user_avatar_mtime) {
            self.user_avatar_path = Some(path);
            self.user_avatar_mtime = Some(mtime);
            self.user_avatar_sm = Some(sm);
            self.user_avatar_lg = Some(lg);
        }
    }

    fn set_cava_want(&mut self, want: bool) {
        if self.cava_want != want {
            self.cava_want = want;
            let (lock, cvar) = &*self.cava_ctrl;
            *lock.lock().unwrap() = want;
            cvar.notify_all();
        }
    }

    fn queue_pill_draw(&self) {
        let (px, py, pw, ph) = self.current_pill_rect();
        self.drawing_area.queue_draw_area(
            (px as i32 - 2).max(0),
            (py as i32 - 2).max(0),
            pw as i32 + 4,
            ph as i32 + 4,
        );
    }

    fn stop_anim(&mut self) {
        if let Some(id) = self.anim_timer_id.take() {
            id.remove();
        }
    }

    fn sync_clock_timer(st_rc: &Rc<RefCell<Self>>, active: bool) {
        let has_timer = st_rc.borrow().clock_timer_id.is_some();
        if active && !has_timer {
            let st_weak = Rc::downgrade(st_rc);
            let id = glib::timeout_add_local(Duration::from_millis(1000), move || {
                let Some(rc) = st_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let mut st = rc.borrow_mut();
                if st.window.get_visible() && !st.has_active_hud() && !st.has_active_usb() && !st.has_active_notif() {
                    let fmt = if st.hovered { "%H:%M:%S" } else { "%H:%M" };
                    let cur_str = Local::now().format(fmt).to_string();
                    if cur_str != st.last_clock_str {
                        st.last_clock_str = cur_str;
                        st.drawing_area.queue_draw();
                    }
                }
                glib::ControlFlow::Continue
            });
            st_rc.borrow_mut().clock_timer_id = Some(id);
        } else if !active && has_timer {
            if let Some(id) = st_rc.borrow_mut().clock_timer_id.take() {
                id.remove();
            }
        }
    }

    fn sync_lyric_timer(st_rc: &Rc<RefCell<Self>>) {
        let want_timer = {
            let st = st_rc.borrow();
            st.active_player.as_ref().map(|p| p.status == "Playing").unwrap_or(false)
                && !st.lyrics_lines.is_empty()
        };
        let has_timer = st_rc.borrow().lyric_timer_id.is_some();
        if want_timer && !has_timer {
            let st_weak = Rc::downgrade(st_rc);
            let id = glib::timeout_add_local(Duration::from_millis(300), move || {
                let Some(rc) = st_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let mut st = rc.borrow_mut();
                let keep = st.active_player.as_ref().map(|p| p.status == "Playing").unwrap_or(false)
                    && !st.lyrics_lines.is_empty();
                if !keep {
                    st.lyric_timer_id = None;
                    return glib::ControlFlow::Break;
                }
                if st.window.get_visible() && !st.has_active_hud() && !st.has_active_usb() && !st.has_active_notif() {
                    st.queue_pill_draw();
                }
                glib::ControlFlow::Continue
            });
            st_rc.borrow_mut().lyric_timer_id = Some(id);
        } else if !want_timer && has_timer {
            if let Some(id) = st_rc.borrow_mut().lyric_timer_id.take() {
                id.remove();
            }
        }
    }

    fn ensure_anim(st_rc: &Rc<RefCell<Self>>, interval_ms: u32) {
        let need_start = {
            let mut st = st_rc.borrow_mut();
            if st.anim_timer_id.is_none() {
                st.last_anim_time = Instant::now();
                st.anim_interval_ms = interval_ms;
                true
            } else if interval_ms < st.anim_interval_ms {
                if let Some(old) = st.anim_timer_id.take() {
                    old.remove();
                }
                st.anim_interval_ms = interval_ms;
                true
            } else {
                false
            }
        };
        if need_start {
            Self::schedule_anim_tick(st_rc, interval_ms);
        }
    }

    fn schedule_anim_tick(st_rc: &Rc<RefCell<Self>>, interval_ms: u32) {
        let st_weak = Rc::downgrade(st_rc);
        let id = glib::timeout_add_local_full(
            Duration::from_millis(interval_ms as u64),
            glib::Priority::HIGH,
            move || {
                let Some(rc) = st_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let mut reschedule: Option<u32> = None;
                let cont = {
                    let mut st = rc.borrow_mut();
                    let now = Instant::now();
                    let dt = now.duration_since(st.last_anim_time).as_secs_f64().clamp(0.001, 0.15);
                    st.last_anim_time = now;

                    let geom_alpha = 1.0 - (-19.7 * dt).exp();
                    let cava_up_alpha = 1.0 - (-35.8 * dt).exp();
                    let cava_down_alpha = 1.0 - (-17.3 * dt).exp();

                    let geom_moving = (st.tgt_w - st.cur_w).abs() >= 0.5
                        || (st.tgt_h - st.cur_h).abs() >= 0.5
                        || (st.tgt_r - st.cur_r).abs() >= 0.5
                        || (st.tgt_expand - st.expand_t).abs() >= 0.02
                        || (st.tgt_alpha - st.island_alpha).abs() >= 0.03;
                    if geom_moving {
                        st.cur_w += (st.tgt_w - st.cur_w) * geom_alpha;
                        st.cur_h += (st.tgt_h - st.cur_h) * geom_alpha;
                        st.cur_r += (st.tgt_r - st.cur_r) * geom_alpha;
                        st.expand_t += (st.tgt_expand - st.expand_t) * geom_alpha;
                        st.island_alpha += (st.tgt_alpha - st.island_alpha) * geom_alpha;
                    }

                    let mut cava_moving = false;
                    if st.cava_want {
                        for i in 0..CAVA_BAR_COUNT {
                            let diff = st.cava_targets[i] - st.cava_bars[i];
                            if diff.abs() > 0.01 {
                                st.cava_bars[i] += diff * cava_up_alpha;
                                cava_moving = true;
                            } else {
                                st.cava_bars[i] = st.cava_targets[i];
                            }
                        }
                    } else {
                        for i in 0..CAVA_BAR_COUNT {
                            let diff = 0.12 - st.cava_bars[i];
                            if diff.abs() > 0.01 {
                                st.cava_bars[i] += diff * cava_down_alpha;
                                cava_moving = true;
                            } else {
                                st.cava_bars[i] = 0.12;
                            }
                        }
                    }

                    let notif_anim = st.has_active_notif()
                        && !st.notif.as_ref().map(|n| n.dnd).unwrap_or(false)
                        && !st.notif_hovered;

                    let still_geom_moving = (st.tgt_w - st.cur_w).abs() >= 0.5
                        || (st.tgt_h - st.cur_h).abs() >= 0.5
                        || (st.tgt_r - st.cur_r).abs() >= 0.5
                        || (st.tgt_expand - st.expand_t).abs() >= 0.02
                        || (st.tgt_alpha - st.island_alpha).abs() >= 0.03;

                    if !still_geom_moving && !cava_moving && !notif_anim {
                        st.cur_w = st.tgt_w;
                        st.cur_h = st.tgt_h;
                        st.cur_r = st.tgt_r;
                        st.expand_t = st.tgt_expand;
                        st.island_alpha = st.tgt_alpha;
                        st.anim_timer_id = None;
                        if st.closing {
                            st.closing = false;
                            if st.window.get_visible() {
                                st.window.hide();
                                st.update_input_shape();
                            }
                            return glib::ControlFlow::Break;
                        }
                        st.update_input_shape();
                        st.drawing_area.queue_draw();
                        return glib::ControlFlow::Break;
                    }

                    st.update_input_shape();
                    let want_ms = if still_geom_moving {
                        st.drawing_area.queue_draw();
                        16
                    } else {
                        st.queue_pill_draw();
                        if cava_moving { 33 } else { 66 }
                    };

                    if want_ms != st.anim_interval_ms {
                        st.anim_interval_ms = want_ms;
                        st.anim_timer_id = None;
                        reschedule = Some(want_ms);
                        false
                    } else {
                        true
                    }
                };
                if let Some(ms) = reschedule {
                    Self::schedule_anim_tick(&rc, ms);
                    return glib::ControlFlow::Break;
                }
                if cont { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
            },
        );
        st_rc.borrow_mut().anim_timer_id = Some(id);
    }

    fn recompute_target(st_rc: &Rc<RefCell<Self>>, raise_win: bool) {
        let (clock_active, want_visible, need_show_anim, need_anim) = {
            let mut st = st_rc.borrow_mut();
            if st.fullscreen {
                st.set_cava_want(false);
                st.hovered = false;
                st.notif_hovered = false;
                st.closing = false;
                st.island_alpha = 0.0;
                st.tgt_alpha = 0.0;
                st.stop_anim();
                if st.window.get_visible() {
                    st.window.hide();
                    st.update_input_shape();
                }
                drop(st);
                Self::sync_clock_timer(st_rc, false);
                return;
            }

            let hud_on = st.has_active_hud();
            if !hud_on {
                st.hud = None;
            }
            let usb_on = st.has_active_usb();
            if !usb_on {
                st.usb_hud = None;
                st.usb_hovered = false;
            }
            let notif_on = st.has_active_notif();
            if !notif_on {
                st.notif = None;
                st.notif_hovered = false;
            }

            let is_playing = st.active_player.as_ref().map(|p| p.status == "Playing").unwrap_or(false);
            let has_player = st.active_player.is_some();
            if !has_player && st.page == Page::Media {
                st.page = Page::Clock;
            }
            let show_controls = st.page == Page::Controls;
            let show_user = st.page == Page::User;
            let show_notifs = st.page == Page::Notifs;
            let show_clock = st.page == Page::Clock || (!has_player && !show_controls && !show_user && !show_notifs);

            let want_visible = if hud_on {
                st.set_cava_want(false);
                st.tgt_w = HUD_W;
                st.tgt_h = HUD_H;
                st.tgt_r = HUD_R;
                st.tgt_expand = 0.0;
                true
            } else if usb_on {
                st.set_cava_want(false);
                st.tgt_w = USB_HUD_W;
                st.tgt_h = USB_HUD_H;
                st.tgt_r = USB_HUD_R;
                st.tgt_expand = 0.0;
                true
            } else if notif_on {
                st.set_cava_want(false);
                if st.notif.as_ref().map(|n| n.dnd).unwrap_or(false) {
                    st.tgt_w = NOTIF_DND_W;
                    st.tgt_h = NOTIF_DND_H;
                    st.tgt_r = NOTIF_DND_R;
                } else {
                    st.tgt_w = NOTIF_EXP_W;
                    st.tgt_h = NOTIF_EXP_H;
                    st.tgt_r = NOTIF_EXP_R;
                }
                st.tgt_expand = 0.0;
                true
            } else if show_controls {
                st.set_cava_want(false);
                if st.hovered {
                    st.tgt_w = CTRL_EXPANDED_W;
                    st.tgt_h = CTRL_EXPANDED_H;
                    st.tgt_r = CTRL_EXPANDED_R;
                    st.tgt_expand = 1.0;
                } else {
                    st.tgt_w = CTRL_COLLAPSED_W;
                    st.tgt_h = CTRL_COLLAPSED_H;
                    st.tgt_r = CTRL_COLLAPSED_R;
                    st.tgt_expand = 0.0;
                }
                true
            } else if show_user {
                st.set_cava_want(false);
                if st.hovered {
                    st.tgt_w = USER_EXPANDED_W;
                    st.tgt_h = USER_EXPANDED_H;
                    st.tgt_r = USER_EXPANDED_R;
                    st.tgt_expand = 1.0;
                } else {
                    st.tgt_w = USER_COLLAPSED_W;
                    st.tgt_h = USER_COLLAPSED_H;
                    st.tgt_r = USER_COLLAPSED_R;
                    st.tgt_expand = 0.0;
                }
                true
            } else if show_notifs {
                st.set_cava_want(false);
                if st.hovered {
                    st.tgt_w = NOTIFS_EXPANDED_W;
                    st.tgt_h = NOTIFS_EXPANDED_H;
                    st.tgt_r = NOTIFS_EXPANDED_R;
                    st.tgt_expand = 1.0;
                } else {
                    st.tgt_w = NOTIFS_COLLAPSED_W;
                    st.tgt_h = NOTIFS_COLLAPSED_H;
                    st.tgt_r = NOTIFS_COLLAPSED_R;
                    st.tgt_expand = 0.0;
                }
                true
            } else if show_clock {
                st.set_cava_want(false);
                if st.hovered {
                    st.tgt_w = CLOCK_EXPANDED_W;
                    st.tgt_h = CLOCK_EXPANDED_H;
                    st.tgt_r = CLOCK_EXPANDED_R;
                    st.tgt_expand = 1.0;
                } else {
                    st.tgt_w = CLOCK_COLLAPSED_W;
                    st.tgt_h = CLOCK_COLLAPSED_H;
                    st.tgt_r = CLOCK_COLLAPSED_R;
                    st.tgt_expand = 0.0;
                }
                true
            } else if has_player {
                st.set_cava_want(is_playing);
                if st.hovered {
                    st.tgt_w = EXPANDED_W;
                    st.tgt_h = if !st.lyrics_lines.is_empty() { EXPANDED_LYRICS_H } else { EXPANDED_H };
                    st.tgt_r = EXPANDED_R;
                    st.tgt_expand = 1.0;
                } else {
                    st.tgt_w = COLLAPSED_W;
                    st.tgt_h = COLLAPSED_H;
                    st.tgt_r = COLLAPSED_R;
                    st.tgt_expand = 0.0;
                }
                true
            } else {
                st.set_cava_want(false);
                st.hovered = false;
                false
            };

            let clock_active = want_visible && !hud_on && !usb_on && !notif_on && show_clock;
            if !want_visible {
                if st.window.get_visible() {
                    st.closing = true;
                    st.tgt_w = 28.0;
                    st.tgt_h = 12.0;
                    st.tgt_r = 6.0;
                    st.tgt_expand = 0.0;
                    st.tgt_alpha = 0.0;
                    st.drawing_area.queue_draw();
                    (clock_active, false, false, true)
                } else {
                    st.closing = false;
                    st.stop_anim();
                    (clock_active, false, false, false)
                }
            } else {
                st.closing = false;
                st.tgt_alpha = 1.0;
                if !st.window.get_visible() {
                    st.cur_w = 36.0;
                    st.cur_h = 14.0;
                    st.cur_r = 7.0;
                    st.expand_t = 0.0;
                    st.island_alpha = 0.0;
                    st.position_window();
                    st.window.show_all();
                    st.raise_window();
                    st.update_input_shape();
                    st.drawing_area.queue_draw();
                    (clock_active, true, true, true)
                } else {
                    if raise_win {
                        st.raise_window();
                    }
                    st.drawing_area.queue_draw();
                    (clock_active, true, false, true)
                }
            }
        };

        Self::sync_clock_timer(st_rc, clock_active);
        if (want_visible || need_show_anim || need_anim) && need_anim {
            Self::ensure_anim(st_rc, 16);
        }
    }

    fn refresh_controls_async(&self) {
        let tx = self.tx.clone();
        let caff = self.caffeine_on;
        thread::spawn(move || {
            let st = query_controls_state(caff);
            let _ = tx.send(IslandEvent::ControlsState(st));
        });
    }

    fn toggle_control_item(&mut self, key: &str) {
        let cmd: Vec<String> = match key {
            "wifi" => {
                let nxt = !self.ctrl_state.wifi_on;
                self.ctrl_state.wifi_on = nxt;
                vec!["nmcli".into(), "radio".into(), "wifi".into(), if nxt { "on" } else { "off" }.into()]
            }
            "bt" => {
                let nxt = !self.ctrl_state.bt_on;
                self.ctrl_state.bt_on = nxt;
                vec!["bluetoothctl".into(), "power".into(), if nxt { "on" } else { "off" }.into()]
            }
            "dnd" => {
                let nxt = !self.ctrl_state.dnd_on;
                self.ctrl_state.dnd_on = nxt;
                vec![
                    "dunstctl".into(),
                    "set-paused".into(),
                    if nxt { "true" } else { "false" }.into(),
                ]
            }
            "caffeine" => {
                self.caffeine_on = !self.caffeine_on;
                self.ctrl_state.caffeine_on = self.caffeine_on;
                if self.caffeine_on {
                    vec!["sh".into(), "-c".into(), "xset s off -dpms".into()]
                } else {
                    vec!["sh".into(), "-c".into(), "xset s on +dpms".into()]
                }
            }
            _ => return,
        };
        self.drawing_area.queue_draw();
        let tx = self.tx.clone();
        let caff = self.caffeine_on;
        thread::spawn(move || {
            let _ = Command::new(&cmd[0]).args(&cmd[1..]).output();
            thread::sleep(Duration::from_millis(250));
            let st = query_controls_state(caff);
            let _ = tx.send(IslandEvent::ControlsState(st));
        });
    }

    fn handle_swipe(st_rc: &Rc<RefCell<Self>>, vertical_up: bool, direction: isize) {
        let should_refresh_ctrl = {
            let mut st = st_rc.borrow_mut();
            if st.last_swipe_time.elapsed().as_secs_f64() < SWIPE_COOLDOWN {
                return;
            }
            st.last_swipe_time = Instant::now();

            if st.has_active_notif() && !st.has_active_hud() {
                st.notif = None;
                st.notif_hovered = false;
                if let Some(id) = st.notif_timer_id.take() {
                    id.remove();
                }
                false
            } else if vertical_up {
                if st.clock_pinned && st.active_player.is_none() {
                    st.clock_pinned = false;
                    st.hovered = false;
                } else if st.hovered {
                    st.hovered = false;
                } else {
                    return;
                }
                false
            } else {
                let order: &[Page] = if st.active_player.is_some() {
                    &[Page::Media, Page::Clock, Page::Controls, Page::User, Page::Notifs]
                } else {
                    &[Page::Clock, Page::Controls, Page::User, Page::Notifs]
                };
                let idx = order.iter().position(|&p| p == st.page).unwrap_or(0) as isize;
                let len = order.len() as isize;
                let next_idx = ((idx + direction).rem_euclid(len)) as usize;
                st.page = order[next_idx];
                if st.page == Page::User {
                    st.refresh_user_avatar();
                }
                st.page == Page::Controls
            }
        };
        if should_refresh_ctrl {
            st_rc.borrow().refresh_controls_async();
        }
        Self::recompute_target(st_rc, true);
    }

    fn hit_test(&self, x: f64, y: f64) -> Option<String> {
        if self.has_active_usb() && !self.has_active_hud() {
            for (name, rect) in &self.usb_hits {
                if rect.contains(x, y) {
                    return Some((*name).to_string());
                }
            }
            return None;
        }
        if self.expand_t < 0.7 || self.has_active_hud() || self.has_active_notif() {
            return None;
        }
        match self.page {
            Page::Controls => {
                for (name, rect) in &self.ctrl_hits {
                    if rect.contains(x, y) {
                        return Some((*name).to_string());
                    }
                }
                None
            }
            Page::Notifs => {
                if let Some(rect) = self.hit_notifs_clear {
                    if rect.contains(x, y) {
                        return Some("notifs_clear".to_string());
                    }
                }
                None
            }
            Page::Clock | Page::User => None,
            Page::Media => {
                for (name, opt_rect) in [
                    ("prev", self.hit_prev),
                    ("toggle", self.hit_toggle),
                    ("next", self.hit_next),
                    ("seek", self.hit_seek),
                ] {
                    if let Some(r) = opt_rect {
                        if r.contains(x, y) {
                            return Some(name.to_string());
                        }
                    }
                }
                None
            }
        }
    }

    fn usb_open_action(&self, usb: UsbHud) {
        thread::spawn(move || {
            let mut mp = usb.mountpoint;
            let part = if usb.part.is_empty() { usb.disk } else { usb.part };
            if mp.is_empty() && !part.is_empty() {
                let _ = Command::new("gio").args(["mount", "-d", &format!("/dev/{part}")]).output();
                if let Ok(out) = Command::new("lsblk")
                    .args(["-no", "MOUNTPOINT", &format!("/dev/{part}")])
                    .output()
                {
                    mp = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                }
            }
            if !mp.is_empty() {
                run_detached("thunar", &[&mp]);
            } else {
                run_detached("thunar", &[]);
            }
        });
    }

    fn usb_eject_action(&self, usb: UsbHud) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut ok = false;
            if !usb.mountpoint.is_empty() {
                let r = Command::new("gio").args(["mount", "-u", &usb.mountpoint]).output();
                ok = r.map(|o| o.status.success()).unwrap_or(false);
                if !ok {
                    ok = Command::new("umount")
                        .arg(&usb.mountpoint)
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false);
                }
            }
            if !usb.disk.is_empty() {
                let r3 = Command::new("eject").arg(&format!("/dev/{}", usb.disk)).output();
                ok = ok || r3.map(|o| o.status.success()).unwrap_or(false);
            } else if usb.mountpoint.is_empty() && !usb.part.is_empty() {
                ok = true;
            }
            if ok {
                let _ = tx.send(IslandEvent::Hud {
                    icon: "󰕓".into(),
                    accent: GREEN_HEX.into(),
                    label: format!("Ejected {}", usb.label),
                    pct: None,
                    duration: HUD_DURATION,
                    pct_label: None,
                });
            } else {
                let _ = tx.send(IslandEvent::Hud {
                    icon: "󰀨".into(),
                    accent: RED_HEX.into(),
                    label: format!("Busy: {}", usb.label),
                    pct: None,
                    duration: HUD_DURATION,
                    pct_label: None,
                });
            }
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--toggle-clock") {
        send_signal_to_instance(libc::SIGUSR1);
        return;
    }
    if args.iter().any(|a| a == "--toggle-controls") {
        send_signal_to_instance(libc::SIGUSR2);
        return;
    }

    acquire_single_instance();
    gtk::init().expect("Failed to initialize GTK3");

    let window = gtk::Window::new(gtk::WindowType::Popup);
    window.set_title("DynamicIsland");
    window.set_app_paintable(true);
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_keep_above(true);
    window.stick();
    window.set_default_size(CANVAS_W, CANVAS_H);

    if let Some(screen) = gtk::prelude::WidgetExt::screen(&window) {
        if let Some(visual) = screen.rgba_visual() {
            window.set_visual(Some(&visual));
        }
    }

    let drawing_area = gtk::DrawingArea::new();
    drawing_area.set_size_request(CANVAS_W, CANVAS_H);
    drawing_area.add_events(
        gdk::EventMask::ENTER_NOTIFY_MASK
            | gdk::EventMask::LEAVE_NOTIFY_MASK
            | gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::SCROLL_MASK,
    );
    window.add(&drawing_area);

    let (tx, rx) = glib::MainContext::channel(glib::Priority::DEFAULT);
    let cava_ctrl = Arc::new((Mutex::new(false), Condvar::new()));
    let (user_name, user_display, user_host) = load_user_info();

    let mut initial_state = IslandState {
        window: window.clone(),
        drawing_area: drawing_area.clone(),
        tx: tx.clone(),
        cava_ctrl: cava_ctrl.clone(),
        players: Vec::new(),
        active_player: None,
        fullscreen: false,
        hovered: false,
        hover_btn: None,
        leave_timer_id: None,
        anim_timer_id: None,
        clock_timer_id: None,
        lyric_timer_id: None,
        page: Page::Media,
        clock_pinned: false,
        last_swipe_time: Instant::now() - Duration::from_secs(5),
        drag_active: false,
        drag_start_x: 0.0,
        drag_start_y: 0.0,
        drag_triggered: false,
        drag_ignore: false,
        cur_w: COLLAPSED_W,
        cur_h: COLLAPSED_H,
        cur_r: COLLAPSED_R,
        tgt_w: COLLAPSED_W,
        tgt_h: COLLAPSED_H,
        tgt_r: COLLAPSED_R,
        expand_t: 0.0,
        tgt_expand: 0.0,
        island_alpha: 1.0,
        tgt_alpha: 1.0,
        closing: false,
        polybar_hidden: std::path::Path::new(POLYBAR_HIDDEN_FILE).exists(),
        polybar_mode: read_polybar_mode(),
        last_input_state: None,
        last_anim_time: Instant::now(),
        anim_interval_ms: 16,
        last_clock_str: String::new(),
        hud: None,
        hud_until: Instant::now(),
        hud_timer_id: None,
        usb_hud: None,
        usb_until: Instant::now(),
        usb_timer_id: None,
        usb_hovered: false,
        usb_hits: HashMap::new(),
        notif: None,
        notif_pixbuf: None,
        notif_until: Instant::now(),
        notif_duration: NOTIF_DURATION,
        notif_timer_id: None,
        notif_hovered: false,
        notif_history: Vec::new(),
        hit_notifs_clear: None,
        cava_want: false,
        cava_targets: [0.12; CAVA_BAR_COUNT],
        cava_bars: [0.12; CAVA_BAR_COUNT],
        art_url_loaded: String::new(),
        art_loading_url: String::new(),
        art_pixbuf: None,
        lyrics_key: String::new(),
        lyrics_loading_key: String::new(),
        lyrics_lines: Vec::new(),
        pos_sync_time: Instant::now(),
        caffeine_on: false,
        ctrl_state: ControlState::default(),
        ctrl_hits: HashMap::new(),
        user_name,
        user_display,
        user_host,
        user_avatar_path: None,
        user_avatar_mtime: None,
        user_avatar_sm: None,
        user_avatar_lg: None,
        bat_paths: discover_power_paths(),
        hit_prev: None,
        hit_toggle: None,
        hit_next: None,
        hit_seek: None,
    };
    initial_state.refresh_user_avatar();
    initial_state.position_window();

    let state = Rc::new(RefCell::new(initial_state));

    // Realize -> initial input shape
    {
        let st = state.clone();
        window.connect_realize(move |_| {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.update_input_shape();
            }
        });
    }

    // Draw handler
    {
        let st_rc = state.clone();
        drawing_area.connect_draw(move |_, cr| {
            let mut st = st_rc.borrow_mut();
            cr.set_operator(cairo::Operator::Clear);
            let _ = cr.paint();
            cr.set_operator(cairo::Operator::Over);

            let (px, py, pw, ph) = st.current_pill_rect();
            let pr = st.cur_r;
            let seamless = !st.polybar_hidden && (st.polybar_mode == "top" || st.polybar_mode == "bottom");
            let ear = if seamless { current_ear(ph, pr) } else { 0.0 };
            let a = st.island_alpha.clamp(0.0, 1.0);
            let is_bottom = st.is_bottom();

            if is_bottom {
                notch_path_bottom(cr, px, py, pw, ph, pr, ear);
            } else {
                notch_path(cr, px, py, pw, ph, pr, ear);
            }
            cr.set_source_rgba(BG_COLOR.0, BG_COLOR.1, BG_COLOR.2, BG_COLOR.3 * a);
            let _ = cr.fill();

            if a <= 0.01 {
                return glib::Propagation::Proceed;
            }

            let _ = cr.save();
            if is_bottom {
                notch_path_bottom(cr, px, py, pw, ph, pr, ear);
            } else {
                notch_path(cr, px, py, pw, ph, pr, ear);
            }
            cr.clip();

            let fade_group = a < 0.99;
            if fade_group {
                cr.push_group();
            }

            if st.has_active_hud() {
                if let Some(hud) = st.hud.clone() {
                    draw_hud(cr, &hud, px, py, pw, ph);
                }
            } else if st.has_active_usb() {
                if let Some(usb) = st.usb_hud.clone() {
                    let hov = st.hover_btn.clone();
                    let mut hits = std::mem::take(&mut st.usb_hits);
                    draw_usb_hud(cr, &usb, px, py, pw, ph, hov.as_deref(), &mut hits);
                    st.usb_hits = hits;
                }
            } else if st.has_active_notif() {
                if let Some(notif) = st.notif.clone() {
                    let rem = (st.notif_until.saturating_duration_since(Instant::now())).as_secs_f64();
                    let ratio = rem / st.notif_duration.max(0.1);
                    draw_notification(cr, &notif, st.notif_pixbuf.as_ref(), px, py, pw, ph, st.notif_hovered, ratio);
                }
            } else {
                match st.page {
                    Page::Controls => {
                        if st.expand_t < 0.35 {
                            let alpha = (1.0 - st.expand_t / 0.35).max(0.0);
                            draw_controls_collapsed(cr, &st.ctrl_state, px, py, pw, ph, alpha);
                        }
                        if st.expand_t > 0.2 {
                            let alpha = ((st.expand_t - 0.2) / 0.8).min(1.0);
                            let cs = st.ctrl_state.clone();
                            let hov = st.hover_btn.clone();
                            let mut hits = std::mem::take(&mut st.ctrl_hits);
                            draw_controls_expanded(cr, &cs, px, py, pw, alpha, hov.as_deref(), &mut hits);
                            st.ctrl_hits = hits;
                        }
                    }
                    Page::User => {
                        if st.expand_t < 0.35 {
                            let alpha = (1.0 - st.expand_t / 0.35).max(0.0);
                            draw_user_collapsed(cr, &st.user_name, st.user_avatar_sm.as_ref(), px, py, pw, ph, alpha);
                        }
                        if st.expand_t > 0.2 {
                            let alpha = ((st.expand_t - 0.2) / 0.8).min(1.0);
                            let (ac, cap, bstat) = read_battery(&st.bat_paths);
                            draw_user_expanded(
                                cr,
                                &st.user_name,
                                &st.user_display,
                                &st.user_host,
                                st.user_avatar_lg.as_ref(),
                                (ac, cap, &bstat),
                                px,
                                py,
                                pw,
                                ph,
                                alpha,
                            );
                        }
                    }
                    Page::Notifs => {
                        if st.expand_t < 0.35 {
                            let alpha = (1.0 - st.expand_t / 0.35).max(0.0);
                            draw_notifs_collapsed(cr, st.notif_history.len(), px, py, pw, ph, alpha);
                        }
                        if st.expand_t > 0.2 {
                            let alpha = ((st.expand_t - 0.2) / 0.8).min(1.0);
                            let hov = st.hover_btn.clone();
                            let mut hit_clr = st.hit_notifs_clear;
                            draw_notifs_expanded(cr, &st.notif_history, px, py, pw, ph, alpha, hov.as_deref(), &mut hit_clr);
                            st.hit_notifs_clear = hit_clr;
                        }
                    }
                    Page::Clock => {
                        if st.expand_t < 0.35 {
                            let alpha = (1.0 - st.expand_t / 0.35).max(0.0);
                            draw_clock_collapsed(cr, px, py, pw, ph, alpha);
                        }
                        if st.expand_t > 0.2 {
                            let alpha = ((st.expand_t - 0.2) / 0.8).min(1.0);
                            draw_clock_expanded(cr, px, py, pw, alpha);
                        }
                    }
                    Page::Media => {
                        if let Some(player) = st.active_player.clone() {
                            let pos_sec = st.effective_position_sec();
                            if st.expand_t < 0.35 {
                                let alpha = (1.0 - st.expand_t / 0.35).max(0.0);
                                draw_collapsed_media(cr, &player, &st.cava_bars, &st.lyrics_lines, pos_sec, px, py, pw, ph, alpha);
                            }
                            if st.expand_t > 0.2 {
                                let alpha = ((st.expand_t - 0.2) / 0.8).min(1.0);
                                let hov = st.hover_btn.clone();
                                let mut hp = st.hit_prev;
                                let mut ht = st.hit_toggle;
                                let mut hn = st.hit_next;
                                let mut hs = st.hit_seek;
                                draw_expanded_media(
                                    cr,
                                    &player,
                                    st.art_pixbuf.as_ref(),
                                    &st.cava_bars,
                                    &st.lyrics_lines,
                                    pos_sec,
                                    px,
                                    py,
                                    pw,
                                    ph,
                                    alpha,
                                    hov.as_deref(),
                                    &mut hp,
                                    &mut ht,
                                    &mut hn,
                                    &mut hs,
                                );
                                st.hit_prev = hp;
                                st.hit_toggle = ht;
                                st.hit_next = hn;
                                st.hit_seek = hs;
                            }
                        } else {
                            if st.expand_t < 0.35 {
                                let alpha = (1.0 - st.expand_t / 0.35).max(0.0);
                                draw_clock_collapsed(cr, px, py, pw, ph, alpha);
                            }
                            if st.expand_t > 0.2 {
                                let alpha = ((st.expand_t - 0.2) / 0.8).min(1.0);
                                draw_clock_expanded(cr, px, py, pw, alpha);
                            }
                        }
                    }
                }
            }

            if fade_group {
                let _ = cr.pop_group_to_source();
                let _ = cr.paint_with_alpha(a);
            }
            let _ = cr.restore();
            glib::Propagation::Proceed
        });
    }

    // Enter / Leave / Motion / Button / Scroll events
    {
        let st_rc = state.clone();
        drawing_area.connect_enter_notify_event(move |_, _| {
            let (recompute, refresh_ctrl) = {
                let mut st = st_rc.borrow_mut();
                if let Some(id) = st.leave_timer_id.take() {
                    id.remove();
                }
                if !st.has_active_hud() {
                    if st.has_active_usb() {
                        st.usb_hovered = true;
                        if let Some(id) = st.usb_timer_id.take() {
                            id.remove();
                        }
                        (false, false)
                    } else if st.has_active_notif() {
                        if !st.notif.as_ref().map(|n| n.dnd).unwrap_or(false) {
                            st.notif_hovered = true;
                            if let Some(id) = st.notif_timer_id.take() {
                                id.remove();
                            }
                        }
                        (false, false)
                    } else if !st.hovered {
                        st.hovered = true;
                        (true, st.page == Page::Controls)
                    } else {
                        (false, false)
                    }
                } else {
                    (false, false)
                }
            };
            if refresh_ctrl {
                st_rc.borrow().refresh_controls_async();
            }
            if recompute {
                IslandState::recompute_target(&st_rc, true);
            }
            glib::Propagation::Proceed
        });
    }

    {
        let st_rc = state.clone();
        drawing_area.connect_leave_notify_event(move |_, _| {
            let mut st = st_rc.borrow_mut();
            if let Some(id) = st.leave_timer_id.take() {
                id.remove();
            }
            let st_weak = Rc::downgrade(&st_rc);
            let id = glib::timeout_add_local(Duration::from_millis(160), move || {
                let Some(rc) = st_weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let need_recompute = {
                    let mut s = rc.borrow_mut();
                    s.leave_timer_id = None;
                    if !s.window.get_visible() {
                        s.hovered = false;
                        s.usb_hovered = false;
                        s.notif_hovered = false;
                        return glib::ControlFlow::Break;
                    }
                    let (px, py) = s
                        .drawing_area
                        .window()
                        .and_then(|w| {
                            gdk::Display::default()
                                .and_then(|d| d.default_seat())
                                .and_then(|seat| seat.pointer())
                                .map(|ptr| {
                                    let (_, x, y, _) = w.device_position(&ptr);
                                    (x, y)
                                })
                        })
                        .unwrap_or((-100, -100));
                    let (rx, ry, rw, rh) = s.current_pill_rect();
                    let inside = (px as f64) >= rx - 2.0
                        && (px as f64) <= rx + rw + 2.0
                        && (py as f64) >= ry - 2.0
                        && (py as f64) <= ry + rh + 2.0;
                    if !inside {
                        s.hovered = false;
                        s.hover_btn = None;
                        if s.usb_hovered {
                            s.usb_hovered = false;
                            if s.usb_hud.is_some() {
                                s.usb_until = Instant::now() + Duration::from_millis(1500);
                                if let Some(old) = s.usb_timer_id.take() {
                                    old.remove();
                                }
                                let w2 = Rc::downgrade(&rc);
                                s.usb_timer_id = Some(glib::timeout_add_local(Duration::from_millis(1550), move || {
                                    if let Some(r2) = w2.upgrade() {
                                        let do_rec = {
                                            let mut s2 = r2.borrow_mut();
                                            s2.usb_timer_id = None;
                                            if !s2.has_active_usb() {
                                                s2.usb_hud = None;
                                                s2.usb_hovered = false;
                                                true
                                            } else {
                                                false
                                            }
                                        };
                                        if do_rec {
                                            IslandState::recompute_target(&r2, true);
                                        }
                                    }
                                    glib::ControlFlow::Break
                                }));
                            }
                        }
                        if s.notif_hovered {
                            s.notif_hovered = false;
                            if s.notif.is_some() {
                                s.notif_until = Instant::now() + Duration::from_millis(1200);
                                s.notif_duration = 1.2;
                                if let Some(old) = s.notif_timer_id.take() {
                                    old.remove();
                                }
                                let w2 = Rc::downgrade(&rc);
                                s.notif_timer_id = Some(glib::timeout_add_local(Duration::from_millis(1250), move || {
                                    if let Some(r2) = w2.upgrade() {
                                        let do_rec = {
                                            let mut s2 = r2.borrow_mut();
                                            s2.notif_timer_id = None;
                                            if !s2.has_active_notif() {
                                                s2.notif = None;
                                                s2.notif_hovered = false;
                                                true
                                            } else {
                                                false
                                            }
                                        };
                                        if do_rec {
                                            IslandState::recompute_target(&r2, true);
                                        }
                                    }
                                    glib::ControlFlow::Break
                                }));
                            }
                        }
                        true
                    } else {
                        false
                    }
                };
                if need_recompute {
                    IslandState::recompute_target(&rc, true);
                }
                glib::ControlFlow::Break
            });
            st.leave_timer_id = Some(id);
            glib::Propagation::Proceed
        });
    }

    {
        let st_rc = state.clone();
        drawing_area.connect_motion_notify_event(move |_, ev| {
            let (ex, ey) = ev.position();
            let swipe_action = {
                let mut st = st_rc.borrow_mut();
                if st.drag_active && !st.drag_triggered && !st.drag_ignore {
                    let dx = ex - st.drag_start_x;
                    let dy = ey - st.drag_start_y;
                    if dx.abs() >= 36.0 && dx.abs() > dy.abs() {
                        st.drag_triggered = true;
                        Some((false, if dx > 0.0 { -1 } else { 1 }))
                    } else if dy <= -22.0 && dy.abs() > dx.abs() {
                        st.drag_triggered = true;
                        Some((true, 1))
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some((vup, dir)) = swipe_action {
                IslandState::handle_swipe(&st_rc, vup, dir);
                return glib::Propagation::Stop;
            }
            let mut st = st_rc.borrow_mut();
            let btn = st.hit_test(ex, ey);
            if btn != st.hover_btn {
                st.hover_btn = btn;
                st.drawing_area.queue_draw();
            }
            glib::Propagation::Proceed
        });
    }

    {
        let st_rc = state.clone();
        drawing_area.connect_button_press_event(move |_, ev| {
            let btn = ev.button();
            if btn == 3 {
                IslandState::handle_swipe(&st_rc, false, 1);
                return glib::Propagation::Stop;
            }
            if btn != 1 {
                return glib::Propagation::Proceed;
            }
            let (ex, ey) = ev.position();
            let mut st = st_rc.borrow_mut();
            let hit = st.hit_test(ex, ey);
            st.drag_active = true;
            st.drag_start_x = ex;
            st.drag_start_y = ey;
            st.drag_triggered = false;
            st.drag_ignore = matches!(
                hit.as_deref(),
                Some("prev" | "toggle" | "next" | "seek" | "bright_bar" | "vol_bar")
            );
            glib::Propagation::Stop
        });
    }

    {
        let st_rc = state.clone();
        drawing_area.connect_button_release_event(move |_, ev| {
            if ev.button() != 1 {
                return glib::Propagation::Proceed;
            }
            let (ex, ey) = ev.position();
            let (need_recompute, refresh_ctrl) = {
                let mut st = st_rc.borrow_mut();
                let was_triggered = st.drag_triggered;
                st.drag_active = false;
                st.drag_triggered = false;
                st.drag_ignore = false;
                if was_triggered {
                    return glib::Propagation::Stop;
                }

                if st.has_active_usb() && !st.has_active_hud() {
                    let hit = st.hit_test(ex, ey);
                    let usb = st.usb_hud.take();
                    st.usb_hovered = false;
                    if let Some(id) = st.usb_timer_id.take() {
                        id.remove();
                    }
                    if let Some(u) = usb {
                        if hit.as_deref() == Some("usb_open") {
                            st.usb_open_action(u);
                        } else if hit.as_deref() == Some("usb_eject") {
                            st.usb_eject_action(u);
                        }
                    }
                    (true, false)
                } else if st.has_active_notif() && !st.has_active_hud() {
                    st.notif = None;
                    st.notif_hovered = false;
                    if let Some(id) = st.notif_timer_id.take() {
                        id.remove();
                    }
                    (true, false)
                } else if st.page == Page::Controls {
                    if st.expand_t < 0.7 {
                        st.hovered = true;
                        (true, true)
                    } else {
                        let hit = st.hit_test(ex, ey);
                        match hit.as_deref() {
                            Some(k @ ("wifi" | "bt" | "dnd" | "caffeine")) => {
                                st.toggle_control_item(k);
                            }
                            Some("bright_bar") => {
                                if let Some(r) = st.ctrl_hits.get("bright_bar").copied() {
                                    let pct = (((ex - r.x1) * 100.0) / (r.x2 - r.x1).max(1.0)).round() as i32;
                                    let pct = pct.clamp(5, 100);
                                    st.ctrl_state.bright = pct;
                                    st.drawing_area.queue_draw();
                                    run_detached("brightnessctl", &["set", &format!("{pct}%")]);
                                }
                            }
                            Some("vol_bar") => {
                                if let Some(r) = st.ctrl_hits.get("vol_bar").copied() {
                                    let pct = (((ex - r.x1) * 100.0) / (r.x2 - r.x1).max(1.0)).round() as i32;
                                    let pct = pct.clamp(0, 100);
                                    st.ctrl_state.vol = pct;
                                    st.ctrl_state.vol_muted = pct == 0;
                                    st.drawing_area.queue_draw();
                                    run_detached("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{pct}%")]);
                                }
                            }
                            _ => {}
                        }
                        (false, false)
                    }
                } else if st.page == Page::Notifs {
                    if st.expand_t >= 0.7 && st.hit_test(ex, ey).as_deref() == Some("notifs_clear") {
                        st.notif_history.clear();
                        st.drawing_area.queue_draw();
                        (false, false)
                    } else {
                        st.hovered = !st.hovered;
                        (true, false)
                    }
                } else if st.page == Page::Clock || st.page == Page::User || st.active_player.is_none() {
                    st.hovered = !st.hovered;
                    (true, false)
                } else if let Some(player) = st.active_player.clone() {
                    if st.expand_t < 0.7 {
                        run_detached("playerctl", &["-p", &player.name, "play-pause"]);
                    } else {
                        match st.hit_test(ex, ey).as_deref() {
                            Some("prev") => run_detached("playerctl", &["-p", &player.name, "previous"]),
                            Some("toggle") => run_detached("playerctl", &["-p", &player.name, "play-pause"]),
                            Some("next") => run_detached("playerctl", &["-p", &player.name, "next"]),
                            Some("seek") => {
                                if player.length > 0 {
                                    if let Some(r) = st.hit_seek {
                                        let ratio = ((ex - r.x1) / (r.x2 - r.x1).max(1.0)).clamp(0.0, 1.0);
                                        let target_sec = ratio * (player.length as f64 / 1_000_000.0);
                                        run_detached("playerctl", &["-p", &player.name, "position", &format!("{target_sec:.1}")]);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    (false, false)
                } else {
                    (false, false)
                }
            };
            if refresh_ctrl {
                st_rc.borrow().refresh_controls_async();
            }
            if need_recompute {
                IslandState::recompute_target(&st_rc, true);
            }
            glib::Propagation::Stop
        });
    }

    {
        let st_rc = state.clone();
        drawing_area.connect_scroll_event(move |_, ev| {
            let dir = ev.direction();
            if dir == gdk::ScrollDirection::Left {
                IslandState::handle_swipe(&st_rc, false, -1);
                return glib::Propagation::Stop;
            }
            if dir == gdk::ScrollDirection::Right {
                IslandState::handle_swipe(&st_rc, false, 1);
                return glib::Propagation::Stop;
            }
            if ev.state().contains(gdk::ModifierType::SHIFT_MASK) {
                let d = if dir == gdk::ScrollDirection::Up { -1 } else { 1 };
                IslandState::handle_swipe(&st_rc, false, d);
                return glib::Propagation::Stop;
            }
            let delta = if dir == gdk::ScrollDirection::Smooth {
                let (dx, dy) = ev.delta();
                if dx.abs() > dy.abs() && dx.abs() >= 0.35 {
                    IslandState::handle_swipe(&st_rc, false, if dx > 0.0 { 1 } else { -1 });
                    return glib::Propagation::Stop;
                }
                if dy < 0.0 { Some("+5%") } else if dy > 0.0 { Some("-5%") } else { None }
            } else if dir == gdk::ScrollDirection::Up {
                Some("+5%")
            } else if dir == gdk::ScrollDirection::Down {
                Some("-5%")
            } else {
                None
            };
            if let Some(d) = delta {
                run_detached("pactl", &["set-sink-volume", "@DEFAULT_SINK@", d]);
            }
            glib::Propagation::Stop
        });
    }

    // Unix signals (SIGUSR1, SIGUSR2, SIGHUP)
    {
        let st_rc = state.clone();
        glib::unix_signal_add_local(libc::SIGUSR1, move || {
            {
                let mut st = st_rc.borrow_mut();
                if st.active_player.is_some() {
                    st.clock_pinned = false;
                    st.page = if st.page != Page::Clock { Page::Clock } else { Page::Media };
                } else if st.clock_pinned && st.page == Page::Clock {
                    st.clock_pinned = false;
                    st.page = Page::Media;
                    st.hovered = false;
                } else {
                    st.clock_pinned = true;
                    st.page = Page::Clock;
                }
            }
            IslandState::recompute_target(&st_rc, true);
            glib::ControlFlow::Continue
        });
    }

    {
        let st_rc = state.clone();
        glib::unix_signal_add_local(libc::SIGUSR2, move || {
            let need_ctrl = {
                let mut st = st_rc.borrow_mut();
                if st.active_player.is_some() {
                    st.clock_pinned = false;
                    st.page = if st.page != Page::Controls { Page::Controls } else { Page::Media };
                } else if st.clock_pinned && st.page == Page::Controls {
                    st.clock_pinned = false;
                    st.page = Page::Media;
                    st.hovered = false;
                } else {
                    st.clock_pinned = true;
                    st.page = Page::Controls;
                }
                st.page == Page::Controls
            };
            if need_ctrl {
                st_rc.borrow().refresh_controls_async();
            }
            IslandState::recompute_target(&st_rc, true);
            glib::ControlFlow::Continue
        });
    }

    {
        let st_rc = state.clone();
        glib::unix_signal_add_local(libc::SIGHUP, move || {
            let visible = {
                let mut st = st_rc.borrow_mut();
                st.polybar_hidden = std::path::Path::new(POLYBAR_HIDDEN_FILE).exists();
                st.polybar_mode = read_polybar_mode();
                st.position_window();
                if st.window.get_visible() {
                    st.update_input_shape();
                    st.raise_window();
                    st.drawing_area.queue_draw();
                    true
                } else {
                    false
                }
            };
            if visible {
                let w = Rc::downgrade(&st_rc);
                glib::timeout_add_local(Duration::from_millis(150), move || {
                    if let Some(rc) = w.upgrade() {
                        let st = rc.borrow();
                        if st.window.get_visible() {
                            st.raise_window();
                        }
                    }
                    glib::ControlFlow::Break
                });
            }
            glib::ControlFlow::Continue
        });
    }

    // Channel receiver for background watcher events
    {
        let st_rc = state.clone();
        rx.attach(None, move |ev| {
            match ev {
                IslandEvent::Players(players) => {
                    let (need_recompute, raise_win, need_draw) = {
                        let mut st = st_rc.borrow_mut();
                        let prev = st.active_player.clone();
                        let was_none = prev.is_none();
                        st.players = players;
                        st.active_player = pick_active_player(&st.players);
                        st.pos_sync_time = Instant::now();

                        if was_none && st.active_player.is_some() {
                            st.page = Page::Media;
                        } else if !was_none && st.active_player.is_none() && st.page == Page::Media {
                            st.page = Page::Clock;
                        }

                        if let Some(p) = st.active_player.clone() {
                            if p.art_url != st.art_url_loaded && p.art_url != st.art_loading_url {
                                st.art_loading_url = p.art_url.clone();
                                if p.art_url.is_empty() {
                                    st.art_url_loaded.clear();
                                    st.art_pixbuf = None;
                                } else {
                                    let tx_a = st.tx.clone();
                                    let url_a = p.art_url.clone();
                                    thread::spawn(move || {
                                        let path = resolve_art_path(&url_a);
                                        let _ = tx_a.send(IslandEvent::ArtLoaded(url_a, path));
                                    });
                                }
                            }
                            let lkey = format!("{}|{}", p.title, p.artist);
                            if lkey != st.lyrics_key && lkey != st.lyrics_loading_key {
                                st.lyrics_loading_key = lkey.clone();
                                st.lyrics_lines.clear();
                                if !p.title.is_empty() {
                                    let tx_l = st.tx.clone();
                                    let title = p.title.clone();
                                    let artist = p.artist.clone();
                                    let dur = p.length as f64 / 1_000_000.0;
                                    thread::spawn(move || {
                                        let lines = fetch_synced_lyrics(&title, &artist, dur);
                                        let _ = tx_l.send(IslandEvent::LyricsLoaded(lkey, lines));
                                    });
                                } else {
                                    st.lyrics_key = lkey;
                                }
                            }
                        } else {
                            st.art_url_loaded.clear();
                            st.art_loading_url.clear();
                            st.art_pixbuf = None;
                            st.lyrics_key.clear();
                            st.lyrics_loading_key.clear();
                            st.lyrics_lines.clear();
                        }

                        let same_id = match (&prev, &st.active_player) {
                            (Some(a), Some(b)) => {
                                a.name == b.name
                                    && a.status == b.status
                                    && a.title == b.title
                                    && a.artist == b.artist
                                    && a.length == b.length
                            }
                            (None, None) => true,
                            _ => false,
                        };
                        let vis = st.window.get_visible();
                        let draw = st.hovered || !st.lyrics_lines.is_empty();
                        (!same_id || !vis, !same_id, draw)
                    };
                    IslandState::sync_lyric_timer(&st_rc);
                    if need_recompute {
                        IslandState::recompute_target(&st_rc, raise_win);
                    } else if need_draw {
                        st_rc.borrow().drawing_area.queue_draw();
                    }
                }
                IslandEvent::ArtLoaded(url, path_opt) => {
                    let mut st = st_rc.borrow_mut();
                    if st.art_loading_url == url {
                        st.art_url_loaded = url;
                        st.art_pixbuf = path_opt.and_then(|p| {
                            gdk_pixbuf::Pixbuf::from_file_at_scale(&p, 58, 58, false).ok()
                        });
                        st.drawing_area.queue_draw();
                    }
                }
                IslandEvent::LyricsLoaded(lkey, lines) => {
                    let applied = {
                        let mut st = st_rc.borrow_mut();
                        if st.lyrics_loading_key == lkey {
                            st.lyrics_key = lkey;
                            st.lyrics_lines = lines;
                            true
                        } else {
                            false
                        }
                    };
                    if applied {
                        IslandState::sync_lyric_timer(&st_rc);
                        IslandState::recompute_target(&st_rc, false);
                    }
                }
                IslandEvent::CavaFrame(vals) => {
                    let want = {
                        let mut st = st_rc.borrow_mut();
                        st.cava_targets = vals;
                        st.window.get_visible() && st.cava_want && !st.has_active_hud()
                    };
                    if want {
                        IslandState::ensure_anim(&st_rc, 33);
                    }
                }
                IslandEvent::Hud { icon, accent, label, pct, duration, pct_label } => {
                    {
                        let mut st = st_rc.borrow_mut();
                        st.hud = Some(HudState { icon, accent, label, pct, pct_label });
                        st.hud_until = Instant::now() + Duration::from_secs_f64(duration);
                        if let Some(old) = st.hud_timer_id.take() {
                            old.remove();
                        }
                        let w = Rc::downgrade(&st_rc);
                        st.hud_timer_id = Some(glib::timeout_add_local(
                            Duration::from_millis((duration * 1000.0) as u64 + 50),
                            move || {
                                if let Some(rc) = w.upgrade() {
                                    let do_rec = {
                                        let mut s = rc.borrow_mut();
                                        s.hud_timer_id = None;
                                        if !s.has_active_hud() {
                                            s.hud = None;
                                            true
                                        } else {
                                            false
                                        }
                                    };
                                    if do_rec {
                                        IslandState::recompute_target(&rc, true);
                                    }
                                }
                                glib::ControlFlow::Break
                            },
                        ));
                    }
                    IslandState::recompute_target(&st_rc, true);
                }
                IslandEvent::Usb(usb) => {
                    {
                        let mut st = st_rc.borrow_mut();
                        st.usb_hud = Some(usb);
                        st.usb_hovered = false;
                        st.usb_until = Instant::now() + Duration::from_secs_f64(USB_HUD_DURATION);
                        if let Some(old) = st.usb_timer_id.take() {
                            old.remove();
                        }
                        let w = Rc::downgrade(&st_rc);
                        st.usb_timer_id = Some(glib::timeout_add_local(
                            Duration::from_millis((USB_HUD_DURATION * 1000.0) as u64 + 50),
                            move || {
                                if let Some(rc) = w.upgrade() {
                                    let do_rec = {
                                        let mut s = rc.borrow_mut();
                                        s.usb_timer_id = None;
                                        if !s.has_active_usb() {
                                            s.usb_hud = None;
                                            s.usb_hovered = false;
                                            true
                                        } else {
                                            false
                                        }
                                    };
                                    if do_rec {
                                        IslandState::recompute_target(&rc, true);
                                    }
                                }
                                glib::ControlFlow::Break
                            },
                        ));
                    }
                    IslandState::recompute_target(&st_rc, true);
                }
                IslandEvent::Notif(notif) => {
                    {
                        let mut st = st_rc.borrow_mut();
                        let mut notif_pb = None;
                        if !notif.dnd {
                            if let Some(ref lp) = notif.art_path {
                                notif_pb = gdk_pixbuf::Pixbuf::from_file_at_scale(lp, 40, 40, false).ok();
                            } else if !notif.app_icon.is_empty() && !notif.app_icon.contains('/') {
                                if let Some(theme) = gtk::IconTheme::default() {
                                    notif_pb = theme.load_icon(&notif.app_icon, 40, gtk::IconLookupFlags::empty()).ok().flatten();
                                }
                            }
                        }
                        st.notif_pixbuf = notif_pb;
                        let dur = if notif.dnd {
                            NOTIF_DND_DURATION
                        } else if notif.urgency == 2 {
                            NOTIF_CRIT_DURATION
                        } else {
                            NOTIF_DURATION
                        };

                        st.notif_history.insert(
                            0,
                            NotifHistoryEntry {
                                time: Local::now().format("%H:%M").to_string(),
                                app: notif.app.clone(),
                                summary: notif.summary.clone(),
                                body: notif.body.clone(),
                                icon: notif.icon.clone(),
                                accent: notif.accent.clone(),
                            },
                        );
                        if st.notif_history.len() > 5 {
                            st.notif_history.truncate(5);
                        }

                        st.notif = Some(notif.clone());
                        st.notif_hovered = false;
                        st.notif_duration = dur;
                        st.notif_until = Instant::now() + Duration::from_secs_f64(dur);

                        if !st.window.get_visible() {
                            if notif.dnd {
                                st.cur_w = 160.0;
                                st.cur_h = 18.0;
                                st.cur_r = 8.0;
                            } else {
                                st.cur_w = COLLAPSED_W;
                                st.cur_h = COLLAPSED_H;
                                st.cur_r = COLLAPSED_R;
                            }
                            st.expand_t = 0.0;
                        }
                        if let Some(old) = st.notif_timer_id.take() {
                            old.remove();
                        }
                        let w = Rc::downgrade(&st_rc);
                        st.notif_timer_id = Some(glib::timeout_add_local(
                            Duration::from_millis((dur * 1000.0) as u64 + 60),
                            move || {
                                if let Some(rc) = w.upgrade() {
                                    let do_rec = {
                                        let mut s = rc.borrow_mut();
                                        s.notif_timer_id = None;
                                        if !s.has_active_notif() {
                                            s.notif = None;
                                            s.notif_hovered = false;
                                            true
                                        } else {
                                            false
                                        }
                                    };
                                    if do_rec {
                                        IslandState::recompute_target(&rc, true);
                                    }
                                }
                                glib::ControlFlow::Break
                            },
                        ));
                    }
                    IslandState::recompute_target(&st_rc, true);
                }
                IslandEvent::Fullscreen(is_fs) => {
                    let changed = {
                        let mut st = st_rc.borrow_mut();
                        if is_fs != st.fullscreen {
                            st.fullscreen = is_fs;
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        IslandState::recompute_target(&st_rc, true);
                    }
                }
                IslandEvent::ControlsState(cs) => {
                    let mut st = st_rc.borrow_mut();
                    st.ctrl_state = cs;
                    if st.window.get_visible() && st.page == Page::Controls {
                        st.drawing_area.queue_draw();
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    start_all_watchers(tx, cava_ctrl);
    IslandState::recompute_target(&state, true);
    gtk::main();
}
