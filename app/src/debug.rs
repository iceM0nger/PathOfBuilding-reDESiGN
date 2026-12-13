//! Debug-build helper for visual tests: renders the window to a PNG, then quits.
//!
//!   POB_DEBUG_SNAPSHOT=/path/shot.png   where to write the image
//!   POB_DEBUG_ACTIONS=win.preferences   actions to run first, comma separated
//!   POB_DEBUG_SECTION=2                 sidebar row to select first
//!   POB_DEBUG_DELAY=1200                milliseconds to wait before capturing
//!   POB_DEBUG_PREFS_PAGE=blur           open Settings on the Blur Help page
//!   POB_DEBUG_TREE=zoom=0.3;alloc=A,B;hover=C;search=fire   tree view state
//!   POB_DEBUG_MATTE=#3a6ea5             stand-in desktop color behind the window
//!
//! Only the window's own pixels are captured: no compositor blur or desktop.

use adw::prelude::*;
use gtk::glib;
use std::time::Duration;

pub fn schedule(window: &adw::ApplicationWindow, sidebar: &gtk::ListBox) {
    let Ok(path) = std::env::var("POB_DEBUG_SNAPSHOT") else { return };

    if let Some(row) = std::env::var("POB_DEBUG_SECTION")
        .ok()
        .and_then(|s| s.parse().ok())
        .and_then(|i| sidebar.row_at_index(i))
    {
        sidebar.select_row(Some(&row));
    }
    for action in std::env::var("POB_DEBUG_ACTIONS").unwrap_or_default().split(',') {
        let action = action.trim();
        if !action.is_empty() {
            let _ = WidgetExt::activate_action(window, action, None);
        }
    }

    let delay = std::env::var("POB_DEBUG_DELAY").ok().and_then(|s| s.parse().ok()).unwrap_or(1200);
    let window = window.clone();
    glib::timeout_add_local_once(Duration::from_millis(delay), move || {
        if let Err(err) = save(&window, &path) {
            eprintln!("snapshot failed: {err}");
        } else {
            eprintln!("snapshot saved to {path}");
        }
        if let Some(app) = window.application() {
            app.quit();
        }
    });
}

fn save(window: &adw::ApplicationWindow, path: &str) -> Result<(), String> {
    let (width, height) = (window.width() as f64, window.height() as f64);
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    let bounds = gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    if let Some(matte) = std::env::var("POB_DEBUG_MATTE").ok().and_then(|c| gtk::gdk::RGBA::parse(c).ok()) {
        snapshot.append_color(&matte, &bounds);
    }
    paintable.snapshot(&snapshot, width, height);
    let node = snapshot.to_node().ok_or("window drew nothing")?;
    let renderer = window.renderer().ok_or("no renderer")?;
    let texture = renderer.render_texture(&node, None);
    texture.save_to_png(path).map_err(|e| e.to_string())
}
