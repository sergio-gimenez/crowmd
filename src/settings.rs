//! Preferences, stored as JSON in the user's config directory.

use std::cell::RefCell;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// "system", "light" or "dark".
    pub style: String,
    pub palette: String,
    /// Color the window with the scheme's own background.
    pub tint: bool,
    pub vim: bool,
    pub writing_font: String,
    pub code_font: String,
    pub preview_serif: bool,
    pub line_numbers: bool,
    pub highlight_line: bool,
    pub wrap: bool,
    /// Home and End stop at the ends of the wrapped line on screen, not of
    /// the whole paragraph.
    pub wrapped_home_end: bool,
    pub sync_scroll: bool,
    pub autosave: bool,
    pub tab_width: u32,
    /// "write", "source", "split" or "preview".
    pub mode: String,
    pub sidebar: bool,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    /// The files in the tabs, and the one on show, to reopen them.
    pub open_files: Vec<String>,
    pub last_file: Option<String>,
    pub welcomed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: "system".into(),
            palette: "adwaita".into(),
            tint: true,
            vim: false,
            writing_font: "Inter 12".into(),
            code_font: "Monospace 11".into(),
            preview_serif: true,
            line_numbers: false,
            highlight_line: false,
            wrap: true,
            wrapped_home_end: true,
            sync_scroll: true,
            autosave: false,
            tab_width: 4,
            mode: "write".into(),
            sidebar: false,
            width: 1180,
            height: 780,
            maximized: false,
            open_files: Vec::new(),
            last_file: None,
            welcomed: false,
        }
    }
}

fn path() -> PathBuf {
    gtk::glib::user_config_dir().join("crowmd").join("settings.json")
}

/// Where they were while the app was called Lucent, up to 0.1.1.
fn old_path() -> PathBuf {
    gtk::glib::user_config_dir().join("lucent").join("settings.json")
}

thread_local! {
    static SETTINGS: RefCell<Settings> = RefCell::new(load());
    static LISTENERS: RefCell<Vec<Box<dyn Fn(&Settings)>>> = const { RefCell::new(Vec::new()) };
}

fn load() -> Settings {
    std::fs::read_to_string(path())
        .or_else(|_| std::fs::read_to_string(old_path()))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn get() -> Settings {
    SETTINGS.with(|s| s.borrow().clone())
}

fn save(s: &Settings) {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(p, json);
    }
}

/// Change settings, persist them and notify every listener.
pub fn update(f: impl FnOnce(&mut Settings)) {
    let snapshot = SETTINGS.with(|s| {
        let mut s = s.borrow_mut();
        let before = s.clone();
        f(&mut s);
        (before != *s).then(|| s.clone())
    });
    if let Some(s) = snapshot {
        save(&s);
        LISTENERS.with(|l| {
            for cb in l.borrow().iter() {
                cb(&s);
            }
        });
    }
}

/// Change settings that nobody needs to react to (window size, last file).
pub fn update_quiet(f: impl FnOnce(&mut Settings)) {
    SETTINGS.with(|s| {
        let mut s = s.borrow_mut();
        f(&mut s);
        save(&s);
    });
}

pub fn connect(f: impl Fn(&Settings) + 'static) {
    LISTENERS.with(|l| l.borrow_mut().push(Box::new(f)));
}
