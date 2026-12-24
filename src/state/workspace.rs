use serde::{Deserialize, Serialize};

pub const HOME_CARD_ID: &str = "home";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub glyph: String,
    pub accent_hex: String,
    pub command: String,
    pub live_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCard {
    pub id: String,
    pub title: String,
    pub glyph: String,
    pub accent_hex: String,
    pub is_home: bool,
    pub killable: bool,
    pub summary: String,
    pub pid: Option<u32>,
}

impl WorkspaceCard {
    pub fn home() -> Self {
        Self {
            id: HOME_CARD_ID.to_string(),
            title: "Start".to_string(),
            glyph: "grid".to_string(),
            accent_hex: "#4CC2FF".to_string(),
            is_home: true,
            killable: false,
            summary: "Metro Live Tiles".to_string(),
            pid: None,
        }
    }

    pub fn from_app(app: &AppInfo, pid: Option<u32>) -> Self {
        Self {
            id: app.id.clone(),
            title: app.name.clone(),
            glyph: app.glyph.clone(),
            accent_hex: app.accent_hex.clone(),
            is_home: false,
            killable: true,
            summary: app.live_summary.clone(),
            pid,
        }
    }
}

/// Manages the 1-card-per-app workspace stack.
///
/// Invariants:
/// - `cards[0]` is always the Home (Metro Grid) card and cannot be killed.
/// - Opening or focusing an app card moves it to the rightmost index (`cards.len() - 1`)
///   so active apps always sit at the front/rightmost position.
/// - Swiping the bottom bar to the right switches across open cards.
/// - Swiping up from any non-home card returns to Home (`active_index = 0`).
#[derive(Debug, Clone)]
pub struct WorkspaceManager {
    cards: Vec<WorkspaceCard>,
    active_index: usize,
}

impl Default for WorkspaceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceManager {
    pub fn new() -> Self {
        Self {
            cards: vec![WorkspaceCard::home()],
            active_index: 0,
        }
    }

    pub fn cards(&self) -> &[WorkspaceCard] {
        &self.cards
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn active_card(&self) -> &WorkspaceCard {
        &self.cards[self.active_index]
    }

    pub fn is_on_home(&self) -> bool {
        self.active_index == 0
    }

    /// Opens an app in its own card next to Home, or focuses its existing card.
    /// The active app card always moves to the rightmost position (`cards.len() - 1`).
    pub fn open_or_focus_app(&mut self, app: &AppInfo, pid: Option<u32>) -> usize {
        if let Some(pos) = self.cards.iter().position(|c| c.id == app.id) {
            if pos != 0 {
                let mut card = self.cards.remove(pos);
                if pid.is_some() {
                    card.pid = pid;
                }
                self.cards.push(card);
                self.active_index = self.cards.len() - 1;
            } else {
                self.active_index = 0;
            }
            return self.active_index;
        }

        self.cards.push(WorkspaceCard::from_app(app, pid));
        self.active_index = self.cards.len() - 1;
        self.active_index
    }

    /// Focuses an existing card by id.
    /// If it is an app card, it moves to the rightmost (frontmost) position.
    pub fn focus_card(&mut self, card_id: &str) -> bool {
        if card_id == HOME_CARD_ID {
            self.active_index = 0;
            return true;
        }
        if let Some(pos) = self.cards.iter().position(|c| c.id == card_id) {
            let card = self.cards.remove(pos);
            self.cards.push(card);
            self.active_index = self.cards.len() - 1;
            true
        } else {
            false
        }
    }

    /// Registers an externally opened OS window as a card if not already tracked.
    pub fn register_external_window(&mut self, id: String, title: String, pid: u32) -> bool {
        if self.cards.iter().any(|c| c.pid == Some(pid) || c.id == id) {
            return false;
        }
        self.cards.push(WorkspaceCard {
            id,
            title,
            glyph: "app".into(),
            accent_hex: "#1C4380".into(),
            is_home: false,
            killable: true,
            summary: format!("Running window (PID {})", pid),
            pid: Some(pid),
        });
        true
    }

    /// Returns to the Home (Metro Grid) card without closing any open app cards.
    pub fn return_home(&mut self) {
        self.active_index = 0;
    }

    /// Bottom-bar swipe right: cycles to the next open card.
    /// From Home, jumps to the most recently active app (rightmost).
    /// From an app card, steps through open cards and wraps back to Home.
    pub fn swipe_right_switch(&mut self) -> &WorkspaceCard {
        if self.cards.len() <= 1 {
            self.active_index = 0;
            return self.active_card();
        }

        if self.active_index == 0 {
            self.active_index = self.cards.len() - 1;
        } else {
            self.active_index -= 1;
        }
        self.active_card()
    }

    /// Bottom-bar swipe left: cycles in the reverse direction.
    pub fn swipe_left_switch(&mut self) -> &WorkspaceCard {
        if self.cards.len() <= 1 {
            self.active_index = 0;
            return self.active_card();
        }

        self.active_index = (self.active_index + 1) % self.cards.len();
        self.active_card()
    }

    /// Kills an app card in Recent Apps. Returns `Some(killed_card)` if closed.
    /// Never kills the Home grid card.
    pub fn kill_card(&mut self, card_id: &str) -> Option<WorkspaceCard> {
        if card_id == HOME_CARD_ID {
            return None;
        }
        let pos = self.cards.iter().position(|c| c.id == card_id)?;
        if !self.cards[pos].killable {
            return None;
        }

        let removed = self.cards.remove(pos);
        if self.active_index >= self.cards.len() {
            self.active_index = self.cards.len() - 1;
        } else if self.active_index > pos {
            self.active_index -= 1;
        } else if self.active_index == pos {
            self.active_index = self.cards.len() - 1;
        }
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_app(id: &str, name: &str) -> AppInfo {
        AppInfo {
            id: id.into(),
            name: name.into(),
            category: "System".into(),
            glyph: "app".into(),
            accent_hex: "#4CC2FF".into(),
            command: id.into(),
            live_summary: "Ready".into(),
        }
    }

    #[test]
    fn home_card_cannot_be_killed() {
        let mut wm = WorkspaceManager::new();
        assert_eq!(wm.cards().len(), 1);
        assert!(wm.kill_card(HOME_CARD_ID).is_none());
        assert_eq!(wm.cards().len(), 1);
        assert!(wm.is_on_home());
    }

    #[test]
    fn opening_and_focusing_moves_active_card_rightmost() {
        let mut wm = WorkspaceManager::new();
        let files = sample_app("files", "File Manager");
        let settings = sample_app("settings", "Settings");
        let calc = sample_app("calc", "Calculator");

        wm.open_or_focus_app(&files, None);
        wm.open_or_focus_app(&settings, None);
        wm.open_or_focus_app(&calc, None);

        let ids: Vec<&str> = wm.cards().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["home", "files", "settings", "calc"]);
        assert_eq!(wm.active_card().id, "calc");

        // Focusing an earlier app moves it to the rightmost position
        assert!(wm.focus_card("files"));
        let ids: Vec<&str> = wm.cards().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["home", "settings", "calc", "files"]);
        assert_eq!(wm.active_card().id, "files");
    }

    #[test]
    fn swipe_right_cycles_and_swipe_up_returns_home() {
        let mut wm = WorkspaceManager::new();
        wm.open_or_focus_app(&sample_app("files", "File Manager"), None);
        wm.open_or_focus_app(&sample_app("mail", "Mail"), None);

        wm.return_home();
        assert!(wm.is_on_home());

        assert_eq!(wm.swipe_right_switch().id, "mail");
        assert_eq!(wm.swipe_right_switch().id, "files");
        assert_eq!(wm.swipe_right_switch().id, "home");
    }

    #[test]
    fn killing_active_app_card_falls_back_cleanly() {
        let mut wm = WorkspaceManager::new();
        wm.open_or_focus_app(&sample_app("files", "File Manager"), None);
        wm.open_or_focus_app(&sample_app("mail", "Mail"), None);

        let killed = wm.kill_card("mail");
        assert!(killed.is_some());
        assert_eq!(wm.cards().len(), 2);
        assert_eq!(wm.active_card().id, "files");

        assert!(wm.kill_card("files").is_some());
        assert_eq!(wm.cards().len(), 1);
        assert!(wm.is_on_home());
    }
}
