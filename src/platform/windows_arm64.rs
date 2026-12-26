#![cfg(target_os = "windows")]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{GUID, Interface, PCWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle, HANDLE, HLOCAL, HWND, LPARAM, LocalFree, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetColorizationColor, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW,
    CreateCompatibleDC, DEVMODEW, DIB_RGB_COLORS, DM_DISPLAYORIENTATION, DM_PELSHEIGHT,
    DM_PELSWIDTH, DMDO_90, DMDO_180, DMDO_270, DMDO_DEFAULT, DeleteDC, DeleteObject,
    ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetDIBits, GetObjectW,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle,
    wlan_interface_state_connected,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, PowerWriteDCValueIndex, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VK_MEDIA_PLAY_PAUSE,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT, SHFILEINFOW,
    SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, SHGetKnownFolderItem,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, FindWindowW, GW_OWNER, GetIconInfo, GetWindow, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, ICONINFO, IsWindowVisible, PostMessageW, SW_HIDE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SetForegroundWindow,
    ShowWindow, WM_CLOSE,
};

use crate::platform::simulator::SimulatorBackend;
use crate::platform::{ExternalWindowInfo, PlatformBackend, SystemStatus};
use crate::state::workspace::AppInfo;

// Power policy GUIDs for native POWRPROF.dll display brightness (zero PowerShell)
const GUID_VIDEO_SUBGROUP: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const GUID_VIDEO_BRIGHTNESS: GUID = GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;

static WINDOW_EVENTS_DIRTY: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn win_event_callback(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    WINDOW_EVENTS_DIRTY.store(true, Ordering::Relaxed);
}

pub struct WindowsArm64Backend {
    taskbar_hidden: bool,
    shell_pid: u32,
    event_hook: Option<HWINEVENTHOOK>,
}

impl Default for WindowsArm64Backend {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WindowsArm64Backend {
    fn drop(&mut self) {
        if let Some(hook) = self.event_hook.take() {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
        // Always restore Windows taskbar and XAML islands on exit so the user is never locked out.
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
        let hook = unsafe {
            let h = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if h.is_invalid() { None } else { Some(h) }
        };
        Self {
            taskbar_hidden: false,
            shell_pid: std::process::id(),
            event_hook: hook,
        }
    }

    fn to_wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn shell_open(target: &str, maximized: bool) {
        let verb = Self::to_wide("open");
        let file = Self::to_wide(target);
        let show_cmd = if maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        };
        unsafe {
            ShellExecuteW(
                HWND::default(),
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                show_cmd,
            );
        }
    }

    fn set_taskbar_visible(visible: bool) {
        let classes = [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "XamlExplorerHostIslandWindow",
            "TopLevelWindowForOverflowXamlIsland",
        ];
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        for cls in classes {
            let wide = Self::to_wide(cls);
            unsafe {
                if let Ok(hwnd) = FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null()) {
                    if !hwnd.is_invalid() {
                        let _ = ShowWindow(hwnd, cmd);
                    }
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

    fn query_wifi_connected() -> Option<bool> {
        unsafe {
            let mut negotiated_version = 0u32;
            let mut client_handle = HANDLE::default();
            if WlanOpenHandle(2, None, &mut negotiated_version, &mut client_handle) != 0 {
                return None;
            }
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            let res = WlanEnumInterfaces(client_handle, None, &mut list_ptr);
            let mut connected = false;
            if res == 0 && !list_ptr.is_null() {
                let count = (*list_ptr).dwNumberOfItems as usize;
                let items = std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count);
                for iface in items {
                    if iface.isState == wlan_interface_state_connected {
                        connected = true;
                        break;
                    }
                }
                WlanFreeMemory(list_ptr as *const core::ffi::c_void);
            }
            let _ = WlanCloseHandle(client_handle, None);
            Some(connected)
        }
    }

    /// Discovers all UWP, Microsoft Store, MSIX, and Win32 apps via shell:AppsFolder.
    fn scan_apps_folder(apps: &mut Vec<AppInfo>) {
        unsafe {
            let Ok(folder): windows::core::Result<IShellItem> =
                SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, HANDLE::default())
            else {
                return;
            };
            let Ok(enum_items): windows::core::Result<IEnumShellItems> =
                folder.BindToHandler(None, &BHID_EnumItems)
            else {
                return;
            };

            let mut item_arr: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            while enum_items.Next(&mut item_arr, Some(&mut fetched)).is_ok() && fetched > 0 {
                if let Some(item) = item_arr[0].take() {
                    let display_name = item
                        .GetDisplayName(SIGDN_NORMALDISPLAY)
                        .ok()
                        .and_then(|pw| {
                            let s = pw.to_string().ok();
                            CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                            s
                        });
                    let parsing_name = item
                        .GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                        .ok()
                        .and_then(|pw| {
                            let s = pw.to_string().ok();
                            CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                            s
                        });

                    if let (Some(name), Some(parsing)) = (display_name, parsing_name) {
                        let lower = name.to_lowercase();
                        if name.is_empty()
                            || lower.contains("uninstall")
                            || lower.contains("readme")
                        {
                            continue;
                        }
                        let id = format!(
                            "uwp-{}",
                            lower
                                .chars()
                                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                .collect::<String>()
                        );
                        if apps
                            .iter()
                            .any(|a| a.id == id || a.name.eq_ignore_ascii_case(&name))
                        {
                            continue;
                        }
                        let command = if parsing.starts_with("shell:") {
                            parsing
                        } else {
                            format!("shell:AppsFolder\\{}", parsing)
                        };
                        apps.push(AppInfo {
                            id,
                            name,
                            category: "Windows App".into(),
                            glyph: "app".into(),
                            accent_hex: "#1A4B8C".into(),
                            command,
                            live_summary: "Windows 11 App".into(),
                        });
                    }
                }
            }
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

        // 1. Discover all UWP / Store / MSIX / Win32 apps via shell:AppsFolder
        Self::scan_apps_folder(&mut apps);

        // 2. Also include classic Start Menu .lnk shortcuts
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

    fn launch_app(&mut self, app: &AppInfo, open_fullscreen: bool) -> Option<u32> {
        if app.command.ends_with(".exe") && !app.command.contains(':') {
            if let Ok(child) = Command::new(&app.command).spawn() {
                return Some(child.id());
            }
        }
        Self::shell_open(&app.command, open_fullscreen);
        None
    }

    fn focus_app(&mut self, _app_id: &str, pid: Option<u32>, open_fullscreen: bool) {
        let Some(target_pid) = pid else {
            return;
        };

        struct FocusCtx {
            pid: u32,
            maximize: bool,
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &*(lparam.0 as *const FocusCtx);
            let mut window_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
            if window_pid == ctx.pid && IsWindowVisible(hwnd).as_bool() {
                let cmd = if ctx.maximize {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_RESTORE
                };
                let _ = ShowWindow(hwnd, cmd);
                let _ = SetForegroundWindow(hwnd);
                return BOOL(0);
            }
            BOOL(1)
        }

        let ctx = FocusCtx {
            pid: target_pid,
            maximize: open_fullscreen,
        };
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(&ctx as *const FocusCtx as isize));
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
            wifi_connected: Self::query_wifi_connected(),
            platform_label: format!("Windows 11 {}", std::env::consts::ARCH),
            is_native_windows: true,
        }
    }

    fn load_system_wallpaper(&self) -> Option<slint::Image> {
        let app_data = std::env::var("APPDATA").ok()?;
        let wallpaper = Path::new(&app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Themes")
            .join("TranscodedWallpaper");
        if wallpaper.exists() {
            slint::Image::load_from_path(&wallpaper).ok()
        } else {
            None
        }
    }

    fn system_accent_color(&self) -> Option<(u8, u8, u8)> {
        let mut color: u32 = 0;
        let mut opaque = BOOL(0);
        unsafe {
            if DwmGetColorizationColor(&mut color, &mut opaque).is_ok() {
                let r = ((color >> 16) & 0xFF) as u8;
                let g = ((color >> 8) & 0xFF) as u8;
                let b = (color & 0xFF) as u8;
                return Some((r, g, b));
            }
        }
        None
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
        // Native POWRPROF.dll display brightness (instant, zero PowerShell)
        let pct = (level.clamp(0.05, 1.0) * 100.0).round() as u32;
        unsafe {
            let mut scheme_ptr: *mut GUID = std::ptr::null_mut();
            if PowerGetActiveScheme(None, &mut scheme_ptr).is_ok() && !scheme_ptr.is_null() {
                let _ = PowerWriteACValueIndex(
                    None,
                    scheme_ptr,
                    Some(&GUID_VIDEO_SUBGROUP),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    pct,
                );
                let _ = PowerWriteDCValueIndex(
                    None,
                    scheme_ptr,
                    Some(&GUID_VIDEO_SUBGROUP),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    pct,
                );
                let _ = PowerSetActiveScheme(None, Some(scheme_ptr));
                let _ = LocalFree(HLOCAL(scheme_ptr as *mut core::ffi::c_void));
            }
        }
    }

    fn get_brightness(&self) -> Option<f32> {
        unsafe {
            let mut scheme_ptr: *mut GUID = std::ptr::null_mut();
            if PowerGetActiveScheme(None, &mut scheme_ptr).is_ok() && !scheme_ptr.is_null() {
                let mut val = 0u32;
                let ok = PowerReadACValueIndex(
                    None,
                    Some(scheme_ptr),
                    Some(&GUID_VIDEO_SUBGROUP),
                    Some(&GUID_VIDEO_BRIGHTNESS),
                    &mut val,
                )
                .is_ok();
                let _ = LocalFree(HLOCAL(scheme_ptr as *mut core::ffi::c_void));
                if ok {
                    return Some((val.min(100) as f32) / 100.0);
                }
            }
        }
        None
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

    fn rotate_screen(&mut self) {
        unsafe {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
                let current = dm.Anonymous1.Anonymous2.dmDisplayOrientation;
                let next = match current {
                    DMDO_DEFAULT => DMDO_90,
                    DMDO_90 => DMDO_180,
                    DMDO_180 => DMDO_270,
                    _ => DMDO_DEFAULT,
                };
                // Swap width & height on 90-degree step
                std::mem::swap(&mut dm.dmPelsWidth, &mut dm.dmPelsHeight);
                dm.Anonymous1.Anonymous2.dmDisplayOrientation = next;
                dm.dmFields = DM_DISPLAYORIENTATION | DM_PELSWIDTH | DM_PELSHEIGHT;
                let _ = ChangeDisplaySettingsExW(
                    PCWSTR::null(),
                    Some(&dm),
                    HWND::default(),
                    CDS_UPDATEREGISTRY,
                    None,
                );
            }
        }
    }

    fn lock_device(&mut self) {
        unsafe {
            let _ = LockWorkStation();
        }
    }

    fn is_start_with_windows(&self) -> bool {
        let subkey = Self::to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value_name = Self::to_wide("WindowsMobileShell");
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                let exists = RegQueryValueExW(
                    hkey,
                    PCWSTR(value_name.as_ptr()),
                    None,
                    None,
                    None,
                    None,
                )
                .is_ok();
                let _ = RegCloseKey(hkey);
                return exists;
            }
        }
        false
    }

    fn set_start_with_windows(&mut self, enabled: bool) {
        let subkey = Self::to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value_name = Self::to_wide("WindowsMobileShell");
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_WRITE,
                &mut hkey,
            )
            .is_ok()
            {
                if enabled {
                    if let Ok(exe) = std::env::current_exe() {
                        let cmd = format!("\"{}\" --shell", exe.to_string_lossy());
                        let wide = Self::to_wide(&cmd);
                        let bytes = std::slice::from_raw_parts(
                            wide.as_ptr() as *const u8,
                            wide.len() * 2,
                        );
                        let _ = RegSetValueExW(
                            hkey,
                            PCWSTR(value_name.as_ptr()),
                            0,
                            REG_SZ,
                            Some(bytes),
                        );
                    }
                } else {
                    let _ = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }

    fn handle_quick_toggle(&mut self, toggle_id: &str, _active: bool) {
        match toggle_id {
            "rotate" => self.rotate_screen(),
            "lock" => self.lock_device(),
            "wifi" => Self::shell_open("ms-settings:network-wifi", false),
            "bluetooth" => Self::shell_open("ms-settings:bluetooth", false),
            "airplane" => Self::shell_open("ms-settings:network-airplanemode", false),
            "battery_saver" => Self::shell_open("ms-settings:batterysaver", false),
            "focus" => Self::shell_open("ms-settings:notifications", false),
            "nearby" => Self::shell_open("ms-settings:crossdevice", false),
            "hotspot" => Self::shell_open("ms-settings:network-mobilehotspot", false),
            _ => {}
        }
    }

    fn enter_shell_mode(&mut self, hide_taskbar: bool) {
        Self::apply_dark_titlebar_to_shell(self.shell_pid);
        if hide_taskbar && !self.taskbar_hidden {
            Self::set_taskbar_visible(false);
            self.taskbar_hidden = true;
        }
    }

    fn take_window_events_dirty(&self) -> bool {
        WINDOW_EVENTS_DIRTY.swap(false, Ordering::Relaxed)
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
            if title == "Program Manager" {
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
                            biHeight: -(h as i32),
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
