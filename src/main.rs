mod platform;
mod state;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use chrono::Local;
use slint::{
    Color, ComponentHandle, Image, LogicalSize, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

use crate::platform::{PlatformBackend, create_backend};
use crate::state::quick_settings::QuickSettingsState;
use crate::state::tiles::TileGridManager;
use crate::state::workspace::{AppInfo, WorkspaceManager};

slint::include_modules!();

struct ShellController {
    backend: Box<dyn PlatformBackend>,
    all_apps: Vec<AppInfo>,
    app_icons: HashMap<String, Image>,
    search_query: String,
    workspace: WorkspaceManager,
    tiles: TileGridManager,
    quick_settings: QuickSettingsState,
    open_apps_fullscreen: bool,
    start_with_windows: bool,
}

impl ShellController {
    fn new() -> Self {
        let backend = create_backend();
        let all_apps = backend.installed_apps();
        let mut app_icons = HashMap::new();
        for app in &all_apps {
            if let Some(icon) = backend.extract_app_icon(&app.command) {
                app_icons.insert(app.id.clone(), icon);
            }
        }
        let tiles = TileGridManager::load_or_default();
        let mut quick_settings = QuickSettingsState::new();
        if let Some(vol) = backend.get_master_volume() {
            quick_settings.volume = vol;
        }
        if let Some(bright) = backend.get_brightness() {
            quick_settings.brightness = bright;
        }
        let start_with_windows = backend.is_start_with_windows();
        Self {
            backend,
            all_apps,
            app_icons,
            search_query: String::new(),
            workspace: WorkspaceManager::new(),
            tiles,
            quick_settings,
            open_apps_fullscreen: true,
            start_with_windows,
        }
    }

    fn custom_icon_for(&self, app_id: &str) -> (bool, Image) {
        if let Some(img) = self.app_icons.get(app_id) {
            (true, img.clone())
        } else {
            (false, Image::default())
        }
    }
}

fn parse_hex_color(hex: &str) -> Color {
    let cleaned = hex.trim_start_matches('#');
    if cleaned.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&cleaned[0..2], 16),
            u8::from_str_radix(&cleaned[2..4], 16),
            u8::from_str_radix(&cleaned[4..6], 16),
        ) {
            return Color::from_rgb_u8(r, g, b);
        }
    }
    Color::from_rgb_u8(28, 67, 128)
}

fn sync_tiles(ui: &ShellWindow, ctrl: &ShellController) {
    let packed = ctrl.tiles.compute_layout();
    let items: Vec<TileModel> = ctrl
        .tiles
        .tiles
        .iter()
        .zip(packed.placements.iter())
        .map(|(t, p)| {
            let (has_custom_icon, custom_icon) = ctrl.custom_icon_for(&t.app_id);
            TileModel {
                app_id: SharedString::from(t.app_id.as_str()),
                title: SharedString::from(t.title.as_str()),
                subtitle: SharedString::from(t.subtitle.as_str()),
                glyph: SharedString::from(t.glyph.as_str()),
                accent: parse_hex_color(&t.accent_hex),
                size: SharedString::from(t.size.as_str()),
                is_live: t.is_live,
                p_col: p.p_col as i32,
                p_row: p.p_row as i32,
                l_col: p.l_col as i32,
                l_row: p.l_row as i32,
                span_w: p.span_w as i32,
                span_h: p.span_h as i32,
                has_custom_icon,
                custom_icon,
            }
        })
        .collect();
    ui.set_portrait_rows(packed.portrait_rows as i32);
    ui.set_landscape_cols(packed.landscape_cols as i32);
    ui.set_tiles(ModelRc::new(VecModel::from(items)));
}

fn sync_apps(ui: &ShellWindow, ctrl: &ShellController) {
    let query = ctrl.search_query.trim().to_lowercase();
    let items: Vec<AppModel> = ctrl
        .all_apps
        .iter()
        .filter(|app| {
            query.is_empty()
                || app.name.to_lowercase().contains(&query)
                || app.category.to_lowercase().contains(&query)
        })
        .map(|app| {
            let (has_custom_icon, custom_icon) = ctrl.custom_icon_for(&app.id);
            AppModel {
                id: SharedString::from(app.id.as_str()),
                name: SharedString::from(app.name.as_str()),
                category: SharedString::from(app.category.as_str()),
                glyph: SharedString::from(app.glyph.as_str()),
                accent: parse_hex_color(&app.accent_hex),
                pinned: ctrl.tiles.is_pinned(&app.id),
                live_summary: SharedString::from(app.live_summary.as_str()),
                has_custom_icon,
                custom_icon,
            }
        })
        .collect();
    ui.set_apps(ModelRc::new(VecModel::from(items)));
}

fn sync_cards(ui: &ShellWindow, ctrl: &ShellController) {
    let active_idx = ctrl.workspace.active_index();
    let items: Vec<CardModel> = ctrl
        .workspace
        .cards()
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (has_custom_icon, custom_icon) = if c.is_home {
                (false, Image::default())
            } else {
                ctrl.custom_icon_for(&c.id)
            };
            CardModel {
                id: SharedString::from(c.id.as_str()),
                title: SharedString::from(c.title.as_str()),
                glyph: SharedString::from(c.glyph.as_str()),
                accent: parse_hex_color(&c.accent_hex),
                is_home: c.is_home,
                killable: c.killable,
                summary: SharedString::from(c.summary.as_str()),
                is_active: i == active_idx,
                has_custom_icon,
                custom_icon,
            }
        })
        .collect();

    if let Some(active) = items.get(active_idx).cloned() {
        ui.set_active_card(active);
    }
    ui.set_active_card_index(active_idx as i32);
    ui.set_cards(ModelRc::new(VecModel::from(items)));
}

fn sync_quick_settings(ui: &ShellWindow, ctrl: &ShellController) {
    let toggles: Vec<ToggleModel> = ctrl
        .quick_settings
        .toggles
        .iter()
        .map(|t| ToggleModel {
            id: SharedString::from(t.id.as_str()),
            label: SharedString::from(t.label.as_str()),
            glyph: SharedString::from(t.glyph.as_str()),
            active: t.active,
            has_chevron: t.has_chevron,
        })
        .collect();

    let wifi_active = ctrl
        .quick_settings
        .toggles
        .iter()
        .find(|t| t.id == "wifi")
        .map(|t| t.active)
        .unwrap_or(false);
    let bt_active = ctrl
        .quick_settings
        .toggles
        .iter()
        .find(|t| t.id == "bluetooth")
        .map(|t| t.active)
        .unwrap_or(false);

    let notifications: Vec<NotificationModel> = ctrl
        .quick_settings
        .notifications
        .iter()
        .map(|n| NotificationModel {
            id: SharedString::from(n.id.as_str()),
            app_name: SharedString::from(n.app_name.as_str()),
            title: SharedString::from(n.title.as_str()),
            body: SharedString::from(n.body.as_str()),
            time_label: SharedString::from(n.time_label.as_str()),
        })
        .collect();

    ui.set_wifi_active(wifi_active);
    ui.set_bluetooth_active(bt_active);
    ui.set_quick_toggles(ModelRc::new(VecModel::from(toggles)));
    ui.set_brightness(ctrl.quick_settings.brightness);
    ui.set_volume(ctrl.quick_settings.volume);
    ui.set_media_playing(ctrl.quick_settings.media_playing);
    ui.set_media_title(SharedString::from(ctrl.quick_settings.media_title.as_str()));
    ui.set_media_artist(SharedString::from(ctrl.quick_settings.media_artist.as_str()));
    ui.set_notifications(ModelRc::new(VecModel::from(notifications)));
}

fn sync_clock_and_system(ui: &ShellWindow, ctrl: &mut ShellController) {
    let now = Local::now();
    let status_time = now.format("%H:%M").to_string();
    let clock_time = now.format("%-I:%M").to_string();
    let clock_date = now.format("%A, %B %-d").to_string();

    ui.set_status_time(SharedString::from(status_time.as_str()));
    ui.set_clock_time(SharedString::from(clock_time.as_str()));
    ui.set_clock_date(SharedString::from(clock_date.as_str()));

    let sys = ctrl.backend.system_status();
    ui.set_battery_percent(sys.battery_percent as i32);
    ui.set_is_charging(sys.is_charging);
    if let Some(wifi) = sys.wifi_connected {
        ui.set_wifi_active(wifi);
    }
    ui.set_platform_label(SharedString::from(sys.platform_label.as_str()));
    ui.set_is_native_windows(sys.is_native_windows);

    // Sync any externally launched Windows 11 top-level app windows into Recent Apps cards
    let mut cards_changed = false;
    for win in ctrl.backend.discover_open_windows() {
        if ctrl.workspace.register_external_window(win.id, win.title, win.pid) {
            cards_changed = true;
        }
    }
    if cards_changed {
        sync_cards(ui, ctrl);
    }

    ctrl.tiles
        .update_live_subtitle("clock", format!("{} · {}", status_time, clock_date));
    sync_tiles(ui, ctrl);
}

fn preset_dimensions(preset: &str) -> (f32, f32, &'static str, &'static str) {
    match preset {
        "phone-portrait" => (390.0, 700.0, "phone", "portrait"),
        "phone-landscape" => (720.0, 390.0, "phone", "landscape"),
        "tablet-landscape" => (1024.0, 640.0, "tablet", "landscape"),
        "tablet-portrait" => (640.0, 760.0, "tablet", "portrait"),
        _ => (390.0, 700.0, "auto", "auto"),
    }
}

fn apply_preset_state(ui: &ShellWindow, preset: &str, resize_window: bool) {
    let (w, h, form_mode, orient_mode) = preset_dimensions(preset);
    ui.set_form_factor_mode(SharedString::from(form_mode));
    ui.set_orientation_mode(SharedString::from(orient_mode));
    ui.set_initial_width(w);
    ui.set_initial_height(h);
    if resize_window {
        ui.window().set_size(LogicalSize::new(w, h));
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = ShellWindow::new()?;
    let controller = Rc::new(RefCell::new(ShellController::new()));

    // Optional CLI startup preset:
    // Windows 11 default: native fullscreen shell (unless --windowed / --phone / --tablet is set)
    // --shell / --hide-taskbar: also hides Windows taskbar and restores it automatically on exit
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hide_taskbar = args.iter().any(|a| a == "--shell" || a == "--hide-taskbar");
    let force_windowed = args.iter().any(|a| {
        a == "--windowed"
            || a == "--phone"
            || a == "--tablet"
            || a == "--phone-landscape"
            || a == "--tablet-portrait"
    });
    let native_fullscreen = cfg!(target_os = "windows") && !force_windowed;

    let mut startup_preset = "phone-portrait";
    for arg in &args {
        if arg == "--tablet" {
            startup_preset = "tablet-landscape";
        } else if arg == "--phone" {
            startup_preset = "phone-portrait";
        } else if arg == "--phone-landscape" {
            startup_preset = "phone-landscape";
        } else if arg == "--tablet-portrait" {
            startup_preset = "tablet-portrait";
        }
    }

    if native_fullscreen {
        ui.set_form_factor_mode(SharedString::from("auto"));
        ui.set_orientation_mode(SharedString::from("auto"));
        ui.window().set_fullscreen(true);
    } else {
        apply_preset_state(&ui, startup_preset, false);
    }

    // After OS window mapping completes, apply Windows shell mode or simulator window size
    let startup_timer = Timer::default();
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        let preset = startup_preset.to_string();
        startup_timer.start(TimerMode::SingleShot, Duration::from_millis(120), move || {
            ctrl_rc.borrow_mut().backend.enter_shell_mode(hide_taskbar);
            if !native_fullscreen {
                if let Some(ui) = ui_weak.upgrade() {
                    apply_preset_state(&ui, &preset, true);
                }
            }
        });
    }

    // Initial full state sync (including native Windows wallpaper & shell preferences)
    {
        let mut ctrl = controller.borrow_mut();
        if let Some(wp) = ctrl.backend.load_system_wallpaper() {
            ui.set_system_wallpaper(wp);
            ui.set_has_system_wallpaper(true);
        }
        let _ = ctrl.backend.system_accent_color();
        ui.set_open_apps_fullscreen(ctrl.open_apps_fullscreen);
        ui.set_start_with_windows(ctrl.start_with_windows);
        sync_clock_and_system(&ui, &mut ctrl);
        sync_apps(&ui, &ctrl);
        sync_cards(&ui, &ctrl);
        sync_quick_settings(&ui, &ctrl);
    }

    // Launch app -> opens card next to Home and moves it to rightmost/frontmost position
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_launch_app(move |app_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            let app_opt = ctrl.all_apps.iter().find(|a| a.id == app_id.as_str()).cloned();
            if let Some(app) = app_opt {
                let fs = ctrl.open_apps_fullscreen;
                let pid = ctrl.backend.launch_app(&app, fs);
                ctrl.workspace.open_or_focus_app(&app, pid);
                ctrl.backend.focus_app(&app.id, pid, fs);
                if let Some(ui) = ui_weak.upgrade() {
                    sync_cards(&ui, &ctrl);
                }
            }
        });
    }

    // Pin / Unpin app to Metro Live Tiles Grid
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_toggle_pin_app(move |app_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            let id = app_id.as_str();
            if ctrl.tiles.is_pinned(id) {
                ctrl.tiles.unpin_app(id);
            } else if let Some(app) = ctrl.all_apps.iter().find(|a| a.id == id).cloned() {
                ctrl.tiles.pin_app(&app);
            }
            ctrl.tiles.save();
            if let Some(ui) = ui_weak.upgrade() {
                sync_tiles(&ui, &ctrl);
                sync_apps(&ui, &ctrl);
            }
        });
    }

    // Tile customization: Resize, Move Prev/Next, Unpin
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_cycle_tile_size(move |app_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if ctrl.tiles.cycle_tile_size(app_id.as_str()) {
                ctrl.tiles.save();
                if let Some(ui) = ui_weak.upgrade() {
                    sync_tiles(&ui, &ctrl);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_move_tile_prev(move |app_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if ctrl.tiles.move_tile(app_id.as_str(), -1) {
                ctrl.tiles.save();
                if let Some(ui) = ui_weak.upgrade() {
                    sync_tiles(&ui, &ctrl);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_move_tile_next(move |app_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if ctrl.tiles.move_tile(app_id.as_str(), 1) {
                ctrl.tiles.save();
                if let Some(ui) = ui_weak.upgrade() {
                    sync_tiles(&ui, &ctrl);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_unpin_tile(move |app_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if ctrl.tiles.unpin_app(app_id.as_str()) {
                ctrl.tiles.save();
                if let Some(ui) = ui_weak.upgrade() {
                    sync_tiles(&ui, &ctrl);
                    sync_apps(&ui, &ctrl);
                }
            }
        });
    }

    // Live search in All Apps sheet
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_search_apps(move |query| {
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.search_query = query.to_string();
            if let Some(ui) = ui_weak.upgrade() {
                sync_apps(&ui, &ctrl);
            }
        });
    }

    // Workspace Card navigation & management
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_focus_card(move |card_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if ctrl.workspace.focus_card(card_id.as_str()) {
                let active = ctrl.workspace.active_card().clone();
                let fs = ctrl.open_apps_fullscreen;
                if !active.is_home {
                    ctrl.backend.focus_app(&active.id, active.pid, fs);
                }
                if let Some(ui) = ui_weak.upgrade() {
                    sync_cards(&ui, &ctrl);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_kill_card(move |card_id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if let Some(killed) = ctrl.workspace.kill_card(card_id.as_str()) {
                ctrl.backend.kill_app(&killed.id, killed.pid);
                if let Some(ui) = ui_weak.upgrade() {
                    sync_cards(&ui, &ctrl);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_return_home(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            if !ctrl.workspace.is_on_home() {
                ctrl.workspace.return_home();
                ctrl.backend.minimize_active_apps();
                if let Some(ui) = ui_weak.upgrade() {
                    sync_cards(&ui, &ctrl);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_swipe_right_card(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            let card = ctrl.workspace.swipe_right_switch().clone();
            let fs = ctrl.open_apps_fullscreen;
            if !card.is_home {
                ctrl.backend.focus_app(&card.id, card.pid, fs);
            }
            if let Some(ui) = ui_weak.upgrade() {
                sync_cards(&ui, &ctrl);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_swipe_left_card(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            let card = ctrl.workspace.swipe_left_switch().clone();
            let fs = ctrl.open_apps_fullscreen;
            if !card.is_home {
                ctrl.backend.focus_app(&card.id, card.pid, fs);
            }
            if let Some(ui) = ui_weak.upgrade() {
                sync_cards(&ui, &ctrl);
            }
        });
    }

    // Quick Settings handlers (wired to real Windows 11 audio, brightness, media & settings)
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_toggle_quick_setting(move |id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            if let Some(active) = ctrl.quick_settings.toggle(id.as_str()) {
                ctrl.backend.handle_quick_toggle(id.as_str(), active);
            }
            if let Some(ui) = ui_weak.upgrade() {
                sync_quick_settings(&ui, &ctrl);
            }
        });
    }
    {
        let ctrl_rc = Rc::clone(&controller);
        ui.on_brightness_changed(move |val| {
            let level = val.clamp(0.0, 1.0);
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.quick_settings.brightness = level;
            ctrl.backend.set_brightness(level);
        });
    }
    {
        let ctrl_rc = Rc::clone(&controller);
        ui.on_volume_changed(move |val| {
            let level = val.clamp(0.0, 1.0);
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.quick_settings.volume = level;
            ctrl.backend.set_master_volume(level);
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_toggle_media_play(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.quick_settings.media_playing = !ctrl.quick_settings.media_playing;
            ctrl.quick_settings.media_title = if ctrl.quick_settings.media_playing {
                "Playing system audio".into()
            } else {
                "Playback paused".into()
            };
            ctrl.backend.toggle_media_play_pause();
            if let Some(ui) = ui_weak.upgrade() {
                sync_quick_settings(&ui, &ctrl);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_clear_notifications(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.quick_settings.clear_notifications();
            if let Some(ui) = ui_weak.upgrade() {
                sync_quick_settings(&ui, &ctrl);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_dismiss_notification(move |id| {
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.quick_settings.dismiss_notification(id.as_str());
            if let Some(ui) = ui_weak.upgrade() {
                sync_quick_settings(&ui, &ctrl);
            }
        });
    }

    // Form Factor & Orientation preset switcher + Shell settings actions
    {
        let ui_weak = ui.as_weak();
        ui.on_apply_form_factor_preset(move |preset| {
            if let Some(ui) = ui_weak.upgrade() {
                apply_preset_state(&ui, preset.as_str(), true);
            }
        });
    }
    {
        ui.on_tile_opacity_changed(move |_val| {});
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_toggle_open_apps_fullscreen(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            ctrl.open_apps_fullscreen = !ctrl.open_apps_fullscreen;
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_open_apps_fullscreen(ctrl.open_apps_fullscreen);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        ui.on_toggle_start_with_windows(move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            let next = !ctrl.start_with_windows;
            ctrl.backend.set_start_with_windows(next);
            ctrl.start_with_windows = next;
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_start_with_windows(next);
            }
        });
    }
    {
        let ctrl_rc = Rc::clone(&controller);
        ui.on_rotate_screen(move || {
            ctrl_rc.borrow_mut().backend.rotate_screen();
        });
    }
    {
        let ctrl_rc = Rc::clone(&controller);
        ui.on_lock_device(move || {
            ctrl_rc.borrow_mut().backend.lock_device();
        });
    }

    // Fast WinEventHook sync timer (500ms) for instant external window card discovery on Windows 11
    let hook_timer = Timer::default();
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        hook_timer.start(TimerMode::Repeated, Duration::from_millis(500), move || {
            let mut ctrl = ctrl_rc.borrow_mut();
            if ctrl.backend.take_window_events_dirty() {
                let mut changed = false;
                for win in ctrl.backend.discover_open_windows() {
                    if ctrl.workspace.register_external_window(win.id, win.title, win.pid) {
                        changed = true;
                    }
                }
                if changed {
                    if let Some(ui) = ui_weak.upgrade() {
                        sync_cards(&ui, &ctrl);
                    }
                }
            }
        });
    }

    // Live clock, system status, and Windows 10 Mobile Live Tile peek phase timer (every 5 seconds)
    let timer = Timer::default();
    {
        let ui_weak = ui.as_weak();
        let ctrl_rc = Rc::clone(&controller);
        let phase = Rc::new(RefCell::new(0_i32));
        timer.start(TimerMode::Repeated, Duration::from_secs(5), move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_rc.borrow_mut();
                sync_clock_and_system(&ui, &mut ctrl);
                let mut p = phase.borrow_mut();
                *p = (*p + 1) % 3;
                ui.set_live_tile_phase(*p);
            }
        });
    }

    ui.run()
}
