use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use super::workspace::AppInfo;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TileSize {
    Small,  // 1x1
    Medium, // 2x2
    Wide,   // 4x2
}

impl TileSize {
    pub fn cycle(self) -> Self {
        match self {
            TileSize::Small => TileSize::Medium,
            TileSize::Medium => TileSize::Wide,
            TileSize::Wide => TileSize::Small,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TileSize::Small => "small",
            TileSize::Medium => "medium",
            TileSize::Wide => "wide",
        }
    }

    pub fn span(self) -> (usize, usize) {
        match self {
            TileSize::Small => (1, 1),
            TileSize::Medium => (2, 2),
            TileSize::Wide => (4, 2),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MetroTile {
    pub app_id: String,
    pub title: String,
    pub subtitle: String,
    pub glyph: String,
    pub accent_hex: String,
    pub size: TileSize,
    pub is_live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedTilePlacement {
    pub p_col: usize,
    pub p_row: usize,
    pub l_col: usize,
    pub l_row: usize,
    pub span_w: usize,
    pub span_h: usize,
}

#[derive(Debug, Clone)]
pub struct PackedGridLayout {
    pub placements: Vec<PackedTilePlacement>,
    pub portrait_rows: usize,
    pub landscape_cols: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TileGridManager {
    pub tiles: Vec<MetroTile>,
}

impl Default for TileGridManager {
    fn default() -> Self {
        Self::default_layout()
    }
}

impl TileGridManager {
    pub fn default_layout() -> Self {
        Self {
            tiles: vec![
                MetroTile {
                    app_id: "edge".into(),
                    title: "Edge".into(),
                    subtitle: "Browser".into(),
                    glyph: "browser".into(),
                    accent_hex: "#1565C0".into(),
                    size: TileSize::Medium,
                    is_live: false,
                },
                MetroTile {
                    app_id: "store".into(),
                    title: "Microsoft Store".into(),
                    subtitle: "Apps & updates".into(),
                    glyph: "store".into(),
                    accent_hex: "#1952A8".into(),
                    size: TileSize::Medium,
                    is_live: false,
                },
                MetroTile {
                    app_id: "files".into(),
                    title: "File Manager".into(),
                    subtitle: "System (C:) · Local drives".into(),
                    glyph: "folder".into(),
                    accent_hex: "#1B4A8A".into(),
                    size: TileSize::Wide,
                    is_live: true,
                },
                MetroTile {
                    app_id: "settings".into(),
                    title: "Settings".into(),
                    subtitle: "System & display".into(),
                    glyph: "settings".into(),
                    accent_hex: "#1D447D".into(),
                    size: TileSize::Medium,
                    is_live: false,
                },
                MetroTile {
                    app_id: "camera".into(),
                    title: "Camera".into(),
                    subtitle: "Photo".into(),
                    glyph: "camera".into(),
                    accent_hex: "#1E3B6E".into(),
                    size: TileSize::Small,
                    is_live: false,
                },
                MetroTile {
                    app_id: "calculator".into(),
                    title: "Calc".into(),
                    subtitle: "Standard".into(),
                    glyph: "calc".into(),
                    accent_hex: "#1E3B6E".into(),
                    size: TileSize::Small,
                    is_live: false,
                },
                MetroTile {
                    app_id: "phone".into(),
                    title: "Phone".into(),
                    subtitle: "Dialer".into(),
                    glyph: "phone".into(),
                    accent_hex: "#145A4A".into(),
                    size: TileSize::Small,
                    is_live: false,
                },
                MetroTile {
                    app_id: "notes".into(),
                    title: "Notes".into(),
                    subtitle: "Text".into(),
                    glyph: "notes".into(),
                    accent_hex: "#1B4E8A".into(),
                    size: TileSize::Small,
                    is_live: false,
                },
                MetroTile {
                    app_id: "mail".into(),
                    title: "Mail".into(),
                    subtitle: "Inbox synced · Live updates".into(),
                    glyph: "mail".into(),
                    accent_hex: "#1257A6".into(),
                    size: TileSize::Wide,
                    is_live: true,
                },
                MetroTile {
                    app_id: "calendar".into(),
                    title: "Calendar".into(),
                    subtitle: "Today".into(),
                    glyph: "calendar".into(),
                    accent_hex: "#1E4B94".into(),
                    size: TileSize::Medium,
                    is_live: true,
                },
                MetroTile {
                    app_id: "photos".into(),
                    title: "Gallery".into(),
                    subtitle: "Recent captures".into(),
                    glyph: "photos".into(),
                    accent_hex: "#1C4585".into(),
                    size: TileSize::Medium,
                    is_live: true,
                },
                MetroTile {
                    app_id: "terminal".into(),
                    title: "Terminal".into(),
                    subtitle: "PowerShell ARM64".into(),
                    glyph: "terminal".into(),
                    accent_hex: "#132B52".into(),
                    size: TileSize::Medium,
                    is_live: false,
                },
                MetroTile {
                    app_id: "music".into(),
                    title: "Media Player".into(),
                    subtitle: "Audio library".into(),
                    glyph: "music".into(),
                    accent_hex: "#6B2358".into(),
                    size: TileSize::Medium,
                    is_live: true,
                },
            ],
        }
    }

    /// Computes tight 2D Metro grid coordinates for both Portrait (4 columns vertical)
    /// and Landscape (4 rows horizontal) layouts, matching MetroUI v4 / Lumia Live Tiles.
    pub fn compute_layout(&self) -> PackedGridLayout {
        const PORTRAIT_COLS: usize = 4;
        const LANDSCAPE_ROWS: usize = 4;

        let mut p_occ: Vec<[bool; PORTRAIT_COLS]> = Vec::new();
        let mut l_occ: Vec<[bool; LANDSCAPE_ROWS]> = Vec::new(); // indexed by [col][row]

        let mut placements = Vec::with_capacity(self.tiles.len());
        let mut max_p_row = 0usize;
        let mut max_l_col = 0usize;

        for tile in &self.tiles {
            let (sw, sh) = tile.size.span();

            // 1. Portrait 2D bin-pack (4 columns, scan top-to-bottom, left-to-right)
            let p_col;
            let mut p_row = 0;
            'p_search: loop {
                for c in 0..=(PORTRAIT_COLS - sw) {
                    let mut fits = true;
                    for dr in 0..sh {
                        let r = p_row + dr;
                        if r < p_occ.len() {
                            for dc in 0..sw {
                                if p_occ[r][c + dc] {
                                    fits = false;
                                    break;
                                }
                            }
                        }
                        if !fits {
                            break;
                        }
                    }
                    if fits {
                        p_col = c;
                        break 'p_search;
                    }
                }
                p_row += 1;
            }
            while p_occ.len() < p_row + sh {
                p_occ.push([false; PORTRAIT_COLS]);
            }
            for dr in 0..sh {
                for dc in 0..sw {
                    p_occ[p_row + dr][p_col + dc] = true;
                }
            }
            max_p_row = max_p_row.max(p_row + sh);

            // 2. Landscape 2D bin-pack (4 rows, scan left-to-right, top-to-bottom)
            let mut l_col = 0;
            let l_row;
            'l_search: loop {
                for r in 0..=(LANDSCAPE_ROWS - sh) {
                    let mut fits = true;
                    for dc in 0..sw {
                        let c = l_col + dc;
                        if c < l_occ.len() {
                            for dr in 0..sh {
                                if l_occ[c][r + dr] {
                                    fits = false;
                                    break;
                                }
                            }
                        }
                        if !fits {
                            break;
                        }
                    }
                    if fits {
                        l_row = r;
                        break 'l_search;
                    }
                }
                l_col += 1;
            }
            while l_occ.len() < l_col + sw {
                l_occ.push([false; LANDSCAPE_ROWS]);
            }
            for dc in 0..sw {
                for dr in 0..sh {
                    l_occ[l_col + dc][l_row + dr] = true;
                }
            }
            max_l_col = max_l_col.max(l_col + sw);

            placements.push(PackedTilePlacement {
                p_col,
                p_row,
                l_col,
                l_row,
                span_w: sw,
                span_h: sh,
            });
        }

        PackedGridLayout {
            placements,
            portrait_rows: max_p_row,
            landscape_cols: max_l_col,
        }
    }

    pub fn is_pinned(&self, app_id: &str) -> bool {
        self.tiles.iter().any(|t| t.app_id == app_id)
    }

    pub fn pin_app(&mut self, app: &AppInfo) -> bool {
        if self.is_pinned(&app.id) {
            return false;
        }
        self.tiles.push(MetroTile {
            app_id: app.id.clone(),
            title: app.name.clone(),
            subtitle: app.live_summary.clone(),
            glyph: app.glyph.clone(),
            accent_hex: app.accent_hex.clone(),
            size: TileSize::Medium,
            is_live: true,
        });
        true
    }

    pub fn unpin_app(&mut self, app_id: &str) -> bool {
        let prev = self.tiles.len();
        self.tiles.retain(|t| t.app_id != app_id);
        self.tiles.len() != prev
    }

    pub fn cycle_tile_size(&mut self, app_id: &str) -> bool {
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.app_id == app_id) {
            tile.size = tile.size.cycle();
            true
        } else {
            false
        }
    }

    pub fn move_tile(&mut self, app_id: &str, delta: isize) -> bool {
        let Some(idx) = self.tiles.iter().position(|t| t.app_id == app_id) else {
            return false;
        };
        let target = idx as isize + delta;
        if target < 0 || target >= self.tiles.len() as isize {
            return false;
        }
        self.tiles.swap(idx, target as usize);
        true
    }

    pub fn update_live_subtitle(&mut self, app_id: &str, subtitle: String) {
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.app_id == app_id) {
            tile.subtitle = subtitle;
        }
    }

    fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("io", "WindowsMobileShell", "windows-mobile-shell")
            .map(|dirs| dirs.config_dir().join("tiles_layout.json"))
    }

    pub fn load_or_default() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default_layout();
        };
        match fs::read_to_string(&path) {
            Ok(data) => serde_json::from_str(&data).unwrap_or_else(|_| Self::default_layout()),
            Err(_) => Self::default_layout(),
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_resize_move_and_unpin_tile() {
        let mut grid = TileGridManager::default_layout();
        let app = AppInfo {
            id: "word".into(),
            name: "Word".into(),
            category: "Productivity".into(),
            glyph: "notes".into(),
            accent_hex: "#1E4B94".into(),
            command: "winword.exe".into(),
            live_summary: "Documents".into(),
        };

        assert!(!grid.is_pinned("word"));
        assert!(grid.pin_app(&app));
        assert!(grid.is_pinned("word"));

        assert!(grid.cycle_tile_size("word"));
        assert_eq!(grid.tiles.last().unwrap().size, TileSize::Wide);

        assert!(grid.move_tile("word", -1));
        assert!(grid.unpin_app("word"));
        assert!(!grid.is_pinned("word"));
    }

    #[test]
    fn metro_2d_bin_packer_packs_small_tiles_into_quadrant_without_overlap() {
        let grid = TileGridManager::default_layout();
        let layout = grid.compute_layout();
        assert_eq!(layout.placements.len(), grid.tiles.len());
        assert!(layout.portrait_rows >= 8);
        assert!(layout.landscape_cols >= 8);

        // Verify 4 small tiles (indices 4..8) pack tightly into columns 2..4, rows 4..6 in portrait
        assert_eq!((layout.placements[4].p_col, layout.placements[4].p_row), (2, 4));
        assert_eq!((layout.placements[5].p_col, layout.placements[5].p_row), (3, 4));
        assert_eq!((layout.placements[6].p_col, layout.placements[6].p_row), (2, 5));
        assert_eq!((layout.placements[7].p_col, layout.placements[7].p_row), (3, 5));
    }
}
