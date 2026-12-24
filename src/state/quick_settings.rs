#[derive(Debug, Clone)]
pub struct QuickToggle {
    pub id: String,
    pub label: String,
    pub glyph: String,
    pub active: bool,
    pub has_chevron: bool,
}

#[derive(Debug, Clone)]
pub struct NotificationItem {
    pub id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub time_label: String,
}

#[derive(Debug, Clone)]
pub struct QuickSettingsState {
    pub toggles: Vec<QuickToggle>,
    pub brightness: f32,
    pub volume: f32,
    pub media_playing: bool,
    pub media_title: String,
    pub media_artist: String,
    pub notifications: Vec<NotificationItem>,
}

impl Default for QuickSettingsState {
    fn default() -> Self {
        Self::new()
    }
}

impl QuickSettingsState {
    pub fn new() -> Self {
        Self {
            toggles: vec![
                QuickToggle {
                    id: "wifi".into(),
                    label: "Wi-Fi".into(),
                    glyph: "wifi".into(),
                    active: true,
                    has_chevron: true,
                },
                QuickToggle {
                    id: "bluetooth".into(),
                    label: "Bluetooth".into(),
                    glyph: "bluetooth".into(),
                    active: true,
                    has_chevron: true,
                },
                QuickToggle {
                    id: "airplane".into(),
                    label: "Airplane mode".into(),
                    glyph: "airplane".into(),
                    active: false,
                    has_chevron: false,
                },
                QuickToggle {
                    id: "battery_saver".into(),
                    label: "Battery saver".into(),
                    glyph: "battery".into(),
                    active: false,
                    has_chevron: false,
                },
                QuickToggle {
                    id: "focus".into(),
                    label: "Focus assist".into(),
                    glyph: "moon".into(),
                    active: false,
                    has_chevron: false,
                },
                QuickToggle {
                    id: "accessibility".into(),
                    label: "Accessibility".into(),
                    glyph: "accessibility".into(),
                    active: false,
                    has_chevron: true,
                },
                QuickToggle {
                    id: "nearby".into(),
                    label: "Nearby sharing".into(),
                    glyph: "share".into(),
                    active: true,
                    has_chevron: false,
                },
                QuickToggle {
                    id: "flashlight".into(),
                    label: "Flashlight".into(),
                    glyph: "flashlight".into(),
                    active: false,
                    has_chevron: false,
                },
                QuickToggle {
                    id: "hotspot".into(),
                    label: "Mobile hotspot".into(),
                    glyph: "hotspot".into(),
                    active: false,
                    has_chevron: false,
                },
            ],
            brightness: 0.78,
            volume: 0.62,
            media_playing: false,
            media_title: "No media playing".into(),
            media_artist: "System Media".into(),
            notifications: vec![
                NotificationItem {
                    id: "sys-1".into(),
                    app_name: "Shell".into(),
                    title: "Windows Mobile Shell ready".into(),
                    body: "Swipe bottom bar right to switch cards, or swipe up and hold for Recent Apps.".into(),
                    time_label: "Now".into(),
                },
            ],
        }
    }

    pub fn toggle(&mut self, id: &str) -> Option<bool> {
        let item = self.toggles.iter_mut().find(|t| t.id == id)?;
        item.active = !item.active;
        Some(item.active)
    }

    pub fn clear_notifications(&mut self) {
        self.notifications.clear();
    }

    pub fn dismiss_notification(&mut self, id: &str) {
        self.notifications.retain(|n| n.id != id);
    }
}
