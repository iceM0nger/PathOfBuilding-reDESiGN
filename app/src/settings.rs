//! User settings, stored as an INI-style key file in
//! `$XDG_CONFIG_HOME/pob-redesign/settings.ini`.

use gtk::glib;
use std::path::PathBuf;

pub const MIN_OPACITY: f64 = 0.40;
pub const MAX_OPACITY: f64 = 1.00;

#[derive(Debug, Clone)]
pub struct Settings {
    /// Background opacity of the main window, `MIN_OPACITY..=1.0`.
    pub opacity: f64,
    /// Unmaximized window size.
    pub window_width: i32,
    pub window_height: i32,
    pub maximized: bool,
    /// Passive tree view: (zoom, centre x, centre y) in tree units.
    pub tree_view: Option<(f64, f64, f64)>,
    /// Class shown on the passive tree.
    pub tree_class: Option<String>,
    /// Ascendancy of that class, if one is chosen.
    pub tree_ascendancy: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            opacity: MAX_OPACITY,
            window_width: 1280,
            window_height: 800,
            maximized: false,
            tree_view: None,
            tree_class: None,
            tree_ascendancy: None,
        }
    }
}

fn path() -> PathBuf {
    glib::user_config_dir().join("pob-redesign").join("settings.ini")
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Self::default();
        let file = glib::KeyFile::new();
        if file.load_from_file(path(), glib::KeyFileFlags::NONE).is_err() {
            return s;
        }
        if let Ok(v) = file.double("appearance", "opacity") {
            s.opacity = v.clamp(MIN_OPACITY, MAX_OPACITY);
        }
        if let (Ok(w), Ok(h)) = (file.integer("window", "width"), file.integer("window", "height")) {
            s.window_width = w.max(360);
            s.window_height = h.max(400);
        }
        s.maximized = file.boolean("window", "maximized").unwrap_or(false);
        if let (Ok(z), Ok(x), Ok(y)) = (
            file.double("tree", "zoom"),
            file.double("tree", "x"),
            file.double("tree", "y"),
        ) {
            s.tree_view = Some((z, x, y));
        }
        s.tree_class = file.string("tree", "class").ok().map(|c| c.to_string());
        s.tree_ascendancy = file
            .string("tree", "ascendancy")
            .ok()
            .map(|a| a.to_string())
            .filter(|a| !a.is_empty());
        s
    }

    pub fn save(&self) {
        let file = glib::KeyFile::new();
        file.set_double("appearance", "opacity", self.opacity);
        file.set_integer("window", "width", self.window_width);
        file.set_integer("window", "height", self.window_height);
        file.set_boolean("window", "maximized", self.maximized);
        if let Some((z, x, y)) = self.tree_view {
            file.set_double("tree", "zoom", z);
            file.set_double("tree", "x", x);
            file.set_double("tree", "y", y);
        }
        if let Some(class) = &self.tree_class {
            file.set_string("tree", "class", class);
        }
        file.set_string("tree", "ascendancy", self.tree_ascendancy.as_deref().unwrap_or(""));
        let path = path();
        if let Some(dir) = path.parent()
            && let Err(err) = std::fs::create_dir_all(dir)
        {
            eprintln!("Couldn't create {}: {err}", dir.display());
            return;
        }
        if let Err(err) = file.save_to_file(&path) {
            eprintln!("Couldn't save {}: {err}", path.display());
        }
    }
}
