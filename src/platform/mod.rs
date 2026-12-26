use crate::state::workspace::AppInfo;

pub mod simulator;
#[cfg(target_os = "windows")]
pub mod windows_arm64;

#[derive(Debug, Clone)]
pub struct SystemStatus {
    pub battery_percent: u8,
    pub is_charging: bool,
    pub wifi_connected: Option<bool>,
    pub platform_label: String,
    pub is_native_windows: bool,
}

#[derive(Debug, Clone)]
pub struct ExternalWindowInfo {
    pub id: String,
    pub title: String,
    pub pid: u32,
}

pub trait PlatformBackend {
    fn installed_apps(&self) -> Vec<AppInfo>;
    fn launch_app(&mut self, app: &AppInfo, open_fullscreen: bool) -> Option<u32>;
    fn focus_app(&mut self, app_id: &str, pid: Option<u32>, open_fullscreen: bool);
    fn minimize_active_apps(&mut self);
    fn kill_app(&mut self, app_id: &str, pid: Option<u32>);
    fn system_status(&self) -> SystemStatus;
    fn extract_app_icon(&self, _command: &str) -> Option<slint::Image> {
        None
    }
    fn load_system_wallpaper(&self) -> Option<slint::Image> {
        None
    }
    fn system_accent_color(&self) -> Option<(u8, u8, u8)> {
        None
    }
    fn set_master_volume(&mut self, _level: f32) {}
    fn get_master_volume(&self) -> Option<f32> {
        None
    }
    fn set_brightness(&mut self, _level: f32) {}
    fn get_brightness(&self) -> Option<f32> {
        None
    }
    fn toggle_media_play_pause(&mut self) {}
    fn handle_quick_toggle(&mut self, _toggle_id: &str, _active: bool) {}
    fn rotate_screen(&mut self) {}
    fn lock_device(&mut self) {}
    fn is_start_with_windows(&self) -> bool {
        false
    }
    fn set_start_with_windows(&mut self, _enabled: bool) {}
    fn enter_shell_mode(&mut self, _hide_taskbar: bool) {}
    fn take_window_events_dirty(&self) -> bool {
        false
    }
    fn discover_open_windows(&self) -> Vec<ExternalWindowInfo> {
        Vec::new()
    }
}

pub fn create_backend() -> Box<dyn PlatformBackend> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows_arm64::WindowsArm64Backend::new())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Box::new(simulator::SimulatorBackend::new())
    }
}
