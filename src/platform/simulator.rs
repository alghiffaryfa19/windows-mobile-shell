use std::collections::HashMap;

use crate::platform::{PlatformBackend, SystemStatus};
use crate::state::workspace::AppInfo;

pub struct SimulatorBackend {
    next_pid: u32,
    running: HashMap<String, u32>,
}

impl Default for SimulatorBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatorBackend {
    pub fn new() -> Self {
        Self {
            next_pid: 4100,
            running: HashMap::new(),
        }
    }

    pub fn builtin_catalog() -> Vec<AppInfo> {
        let mut apps = vec![
            AppInfo {
                id: "clock".into(),
                name: "Alarms and Clock".into(),
                category: "Utilities".into(),
                glyph: "clock".into(),
                accent_hex: "#1E4B94".into(),
                command: "ms-clock:".into(),
                live_summary: "World clock & timers".into(),
            },
            AppInfo {
                id: "calculator".into(),
                name: "Calculator".into(),
                category: "Utilities".into(),
                glyph: "calc".into(),
                accent_hex: "#1A3566".into(),
                command: "calc.exe".into(),
                live_summary: "Standard & scientific".into(),
            },
            AppInfo {
                id: "calendar".into(),
                name: "Calendar".into(),
                category: "Productivity".into(),
                glyph: "calendar".into(),
                accent_hex: "#1E437D".into(),
                command: "outlookcal:".into(),
                live_summary: "Schedule & events".into(),
            },
            AppInfo {
                id: "camera".into(),
                name: "Camera".into(),
                category: "Media".into(),
                glyph: "camera".into(),
                accent_hex: "#1A3566".into(),
                command: "microsoft.windows.camera:".into(),
                live_summary: "Photo & HDR capture".into(),
            },
            AppInfo {
                id: "edge".into(),
                name: "Edge".into(),
                category: "Internet".into(),
                glyph: "browser".into(),
                accent_hex: "#1A4D8F".into(),
                command: "msedge.exe".into(),
                live_summary: "Web browser".into(),
            },
            AppInfo {
                id: "files".into(),
                name: "File Manager".into(),
                category: "System".into(),
                glyph: "folder".into(),
                accent_hex: "#1B3F7A".into(),
                command: "explorer.exe".into(),
                live_summary: "Local files & drives".into(),
            },
            AppInfo {
                id: "photos".into(),
                name: "Gallery".into(),
                category: "Media".into(),
                glyph: "photos".into(),
                accent_hex: "#1C407A".into(),
                command: "ms-photos:".into(),
                live_summary: "Photos & albums".into(),
            },
            AppInfo {
                id: "mail".into(),
                name: "Mail".into(),
                category: "Communication".into(),
                glyph: "mail".into(),
                accent_hex: "#1B4684".into(),
                command: "mailto:".into(),
                live_summary: "Messages & inbox".into(),
            },
            AppInfo {
                id: "store".into(),
                name: "Microsoft Store".into(),
                category: "System".into(),
                glyph: "store".into(),
                accent_hex: "#1D4585".into(),
                command: "ms-windows-store:".into(),
                live_summary: "Apps & updates".into(),
            },
            AppInfo {
                id: "music".into(),
                name: "Media Player".into(),
                category: "Media".into(),
                glyph: "music".into(),
                accent_hex: "#214B8C".into(),
                command: "mswindowsmusic:".into(),
                live_summary: "Audio library".into(),
            },
            AppInfo {
                id: "notes".into(),
                name: "Notepad".into(),
                category: "Productivity".into(),
                glyph: "notes".into(),
                accent_hex: "#1C3E75".into(),
                command: "notepad.exe".into(),
                live_summary: "Quick text notes".into(),
            },
            AppInfo {
                id: "phone".into(),
                name: "Phone".into(),
                category: "Communication".into(),
                glyph: "phone".into(),
                accent_hex: "#1B527A".into(),
                command: "tel:".into(),
                live_summary: "Dialer & contacts".into(),
            },
            AppInfo {
                id: "settings".into(),
                name: "Settings".into(),
                category: "System".into(),
                glyph: "settings".into(),
                accent_hex: "#1D3B6E".into(),
                command: "ms-settings:".into(),
                live_summary: "Device & shell preferences".into(),
            },
            AppInfo {
                id: "terminal".into(),
                name: "Terminal".into(),
                category: "Developer".into(),
                glyph: "terminal".into(),
                accent_hex: "#162E59".into(),
                command: "wt.exe".into(),
                live_summary: "PowerShell & CLI".into(),
            },
            AppInfo {
                id: "weather".into(),
                name: "Weather".into(),
                category: "Utilities".into(),
                glyph: "weather".into(),
                accent_hex: "#19589E".into(),
                command: "bingweather:".into(),
                live_summary: "Forecast & conditions".into(),
            },
        ];
        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        apps
    }
}

impl PlatformBackend for SimulatorBackend {
    fn installed_apps(&self) -> Vec<AppInfo> {
        Self::builtin_catalog()
    }

    fn launch_app(&mut self, app: &AppInfo, _open_fullscreen: bool) -> Option<u32> {
        if let Some(&pid) = self.running.get(&app.id) {
            return Some(pid);
        }
        let pid = self.next_pid;
        self.next_pid += 1;
        self.running.insert(app.id.clone(), pid);
        Some(pid)
    }

    fn focus_app(&mut self, _app_id: &str, _pid: Option<u32>, _open_fullscreen: bool) {
        // Handled visually inside the shell card stack in simulator mode.
    }

    fn minimize_active_apps(&mut self) {
        // No external OS windows to minimize in simulator mode.
    }

    fn kill_app(&mut self, app_id: &str, _pid: Option<u32>) {
        self.running.remove(app_id);
    }

    fn system_status(&self) -> SystemStatus {
        SystemStatus {
            battery_percent: 84,
            is_charging: false,
            wifi_connected: None,
            platform_label: "Linux Simulator".into(),
            is_native_windows: false,
        }
    }
}
