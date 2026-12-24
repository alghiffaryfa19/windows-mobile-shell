#![cfg(target_os = "windows")]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VK_MEDIA_PLAY_PAUSE,
};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, FindWindowW, GW_OWNER, GetIconInfo, GetWindow, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, ICONINFO, IsWindowVisible, PostMessageW, SW_HIDE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow, WM_CLOSE,
};

use crate::platform::simulator::SimulatorBackend;
use crate::platform::{ExternalWindowInfo, PlatformBackend, SystemStatus};
use crate::state::workspace::AppInfo;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WindowsArm64Backend {
    taskbar_hidden: bool,
    shell_pid: u32,
}

impl Default for WindowsArm64Backend {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WindowsArm64Backend {
    fn drop(&mut self) {
        // Always restore Windows taskbar on shell exit so the user is never locked out.
        if self.taskbar_hidden {
            Self::set_taskbar_visible(true);
        }
    }
}

impl WindowsArm64Backend {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        Self {
            taskbar_hidden: false,
            shell_pid: std::process::id(),
        }
    }

    fn to_wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn shell_open(target: &str) {
        let verb = Self::to_wide("open");
        let file = Self::to_wide(target);
        unsafe {
            ShellExecuteW(
                HWND::default(),
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    fn set_taskbar_visible(visible: bool) {
        let tray_class = Self::to_wide("Shell_TrayWnd");
        let secondary_class = Self::to_wide("Shell_SecondaryTrayWnd");
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR(tray_class.as_ptr()), PCWSTR::null()) {
                if !hwnd.is_invalid() {
                    let _ = ShowWindow(hwnd, cmd);
                }
            }
            if let Ok(hwnd) = FindWindowW(PCWSTR(secondary_class.as_ptr()), PCWSTR::null()) {
                if !hwnd.is_invalid() {
                    let _ = ShowWindow(hwnd, cmd);
                }
            }
        }
    }

    fn apply_dark_titlebar_to_shell(shell_pid: u32) {
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let target_pid = lparam.0 as u32;
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == target_pid && IsWindowVisible(hwnd).as_bool() {
                let dark: BOOL = BOOL(1);
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dark as *const BOOL as *const core::ffi::c_void,
                    std::mem::size_of::<BOOL>() as u32,
                );
                return BOOL(0);
            }
            BOOL(1)
        }
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(shell_pid as isize));
        }
    }

    fn audio_endpoint() -> Option<IAudioEndpointVolume> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
        }
    }

    fn scan_start_menu_dir(dir: &Path, apps: &mut Vec<AppInfo>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                Self::scan_start_menu_dir(&path, apps);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("lnk"))
                .unwrap_or(false)
            {
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let lower = stem.to_lowercase();
                if lower.contains("uninstall") || lower.contains("readme") || lower.contains("help") {
                    continue;
                }
                let id = format!(
                    "win-{}",
                    lower
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>()
                );
                if apps.iter().any(|a| a.id == id || a.name.eq_ignore_ascii_case(stem)) {
                    continue;
                }
                apps.push(AppInfo {
                    id,
                    name: stem.to_string(),
                    category: "Installed".into(),
                    glyph: "app".into(),
                    accent_hex: "#1C4380".into(),
                    command: path.to_string_lossy().to_string(),
                    live_summary: "Windows Start Menu App".into(),
                });
            }
        }
    }
}

impl PlatformBackend for WindowsArm64Backend {
    fn installed_apps(&self) -> Vec<AppInfo> {
        let mut apps = SimulatorBackend::builtin_catalog();

        if let Ok(program_data) = std::env::var("ProgramData") {
            let start_dir = Path::new(&program_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs");
            Self::scan_start_menu_dir(&start_dir, &mut apps);
        }

        if let Ok(app_data) = std::env::var("APPDATA") {
            let user_start_dir = Path::new(&app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs");
            Self::scan_start_menu_dir(&user_start_dir, &mut apps);
        }

        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        apps
    }

    fn launch_app(&mut self, app: &AppInfo) -> Option<u32> {
        if app.command.ends_with(".exe") && !app.command.contains(':') {
            if let Ok(child) = Command::new(&app.command).spawn() {
                return Some(child.id());
            }
        }
        Self::shell_open(&app.command);
        None
    }

    fn focus_app(&mut self, _app_id: &str, pid: Option<u32>) {
        let Some(target_pid) = pid else {
            return;
        };

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let expected_pid = lparam.0 as u32;
            let mut window_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
            if window_pid == expected_pid && IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
                return BOOL(0);
            }
            BOOL(1)
        }

        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(target_pid as isize));
        }
    }

    fn minimize_active_apps(&mut self) {
        let shell_pid = self.shell_pid;

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let shell_pid = lparam.0 as u32;
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                if !owner.is_invalid() {
                    return BOOL(1);
                }
            }
            let len = GetWindowTextLengthW(hwnd);
            if len == 0 {
                return BOOL(1);
            }
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == shell_pid {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            } else {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            BOOL(1)
        }

        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(shell_pid as isize));
        }
    }

    fn kill_app(&mut self, _app_id: &str, pid: Option<u32>) {
        let Some(target_pid) = pid else {
            return;
        };

        // 1. Send graceful WM_CLOSE to all visible windows owned by this PID
        unsafe extern "system" fn close_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let expected_pid = lparam.0 as u32;
            let mut window_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
            if window_pid == expected_pid {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            BOOL(1)
        }

        unsafe {
            let _ = EnumWindows(Some(close_cb), LPARAM(target_pid as isize));
            // 2. Fallback termination if process does not exit gracefully
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, target_pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }

    fn system_status(&self) -> SystemStatus {
        let mut status = SYSTEM_POWER_STATUS::default();
        let (battery, charging) = unsafe {
            if GetSystemPowerStatus(&mut status).is_ok() {
                let pct = if status.BatteryLifePercent <= 100 {
                    status.BatteryLifePercent
                } else {
                    100
                };
                (pct, status.ACLineStatus == 1)
            } else {
                (100, true)
            }
        };

        SystemStatus {
            battery_percent: battery,
            is_charging: charging,
            platform_label: format!("Windows 11 {}", std::env::consts::ARCH),
            is_native_windows: true,
        }
    }

    fn set_master_volume(&mut self, level: f32) {
        if let Some(ep) = Self::audio_endpoint() {
            unsafe {
                let _ = ep.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
            }
        }
    }

    fn get_master_volume(&self) -> Option<f32> {
        let ep = Self::audio_endpoint()?;
        unsafe { ep.GetMasterVolumeLevelScalar().ok() }
    }

    fn set_brightness(&mut self, level: f32) {
        let pct = (level.clamp(0.05, 1.0) * 100.0).round() as u32;
        let script = format!(
            "(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods).WmiSetBrightness(1,{})",
            pct
        );
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    fn toggle_media_play_pause(&mut self) {
        let down = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_MEDIA_PLAY_PAUSE,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    ..Default::default()
                },
            },
        };
        let up = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_MEDIA_PLAY_PAUSE,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        };
        unsafe {
            let _ = SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn handle_quick_toggle(&mut self, toggle_id: &str, _active: bool) {
        let uri = match toggle_id {
            "wifi" => Some("ms-settings:network-wifi"),
            "bluetooth" => Some("ms-settings:bluetooth"),
            "airplane" => Some("ms-settings:network-airplanemode"),
            "battery_saver" => Some("ms-settings:powersleep"),
            "focus" => Some("ms-settings:quiethours"),
            "accessibility" => Some("ms-settings:easeofaccess"),
            "nearby" => Some("ms-settings:crossdevice"),
            "hotspot" => Some("ms-settings:network-mobilehotspot"),
            _ => None,
        };
        if let Some(target) = uri {
            Self::shell_open(target);
        }
    }

    fn enter_shell_mode(&mut self, hide_taskbar: bool) {
        Self::apply_dark_titlebar_to_shell(self.shell_pid);
        if hide_taskbar && !self.taskbar_hidden {
            Self::set_taskbar_visible(false);
            self.taskbar_hidden = true;
        }
    }

    fn discover_open_windows(&self) -> Vec<ExternalWindowInfo> {
        struct CollectCtx {
            shell_pid: u32,
            results: Vec<ExternalWindowInfo>,
        }

        unsafe extern "system" fn collect_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut CollectCtx);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                if !owner.is_invalid() {
                    return BOOL(1);
                }
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return BOOL(1);
            }
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == ctx.shell_pid {
                return BOOL(1);
            }

            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut buf);
            if copied <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&buf[..copied as usize]);
            if title == "Program Manager" || title == "Settings" && ctx.results.iter().any(|r| r.pid == win_pid) {
                return BOOL(1);
            }
            if !ctx.results.iter().any(|r| r.pid == win_pid) {
                ctx.results.push(ExternalWindowInfo {
                    id: format!("win-pid-{}", win_pid),
                    title,
                    pid: win_pid,
                });
            }
            BOOL(1)
        }

        let mut ctx = CollectCtx {
            shell_pid: self.shell_pid,
            results: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(collect_cb), LPARAM(&mut ctx as *mut CollectCtx as isize));
        }
        ctx.results
    }

    fn extract_app_icon(&self, command: &str) -> Option<slint::Image> {
        // Extract real Windows .lnk / .exe icon via SHGetFileInfoW + GetDIBits
        if command.contains(':')
            && !command.starts_with(|c: char| {
                c.is_ascii_alphabetic() && command.as_bytes().get(1) == Some(&b':')
            })
        {
            return None;
        }
        let wide_path = Self::to_wide(command);
        let mut shfi = SHFILEINFOW::default();
        let res = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide_path.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut shfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if res == 0 || shfi.hIcon.is_invalid() {
            return None;
        }

        let image = unsafe {
            let mut icon_info = ICONINFO::default();
            let result = if GetIconInfo(shfi.hIcon, &mut icon_info).is_ok() {
                let mut bmp = BITMAP::default();
                let ok = GetObjectW(
                    icon_info.hbmColor,
                    std::mem::size_of::<BITMAP>() as i32,
                    Some(&mut bmp as *mut _ as *mut core::ffi::c_void),
                ) != 0;

                let extracted = if ok && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
                    let w = bmp.bmWidth as u32;
                    let h = bmp.bmHeight as u32;
                    let mut bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: w as i32,
                            biHeight: -(h as i32), // top-down DIB
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut bgra = vec![0u8; (w * h * 4) as usize];
                    let hdc = CreateCompatibleDC(None);
                    let rows = GetDIBits(
                        hdc,
                        icon_info.hbmColor,
                        0,
                        h,
                        Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    let _ = DeleteDC(hdc);

                    if rows > 0 {
                        let mut rgba = vec![0u8; bgra.len()];
                        for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                            dst[0] = src[2];
                            dst[1] = src[1];
                            dst[2] = src[0];
                            dst[3] = src[3];
                        }
                        let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                            &rgba, w, h,
                        );
                        Some(slint::Image::from_rgba8(buf))
                    } else {
                        None
                    }
                } else {
                    None
                };

                if !icon_info.hbmColor.is_invalid() {
                    let _ = DeleteObject(icon_info.hbmColor);
                }
                if !icon_info.hbmMask.is_invalid() {
                    let _ = DeleteObject(icon_info.hbmMask);
                }
                extracted
            } else {
                None
            };
            let _ = DestroyIcon(shfi.hIcon);
            result
        };

        image
    }
}
