mod appearance;
mod engine;
mod tree;
#[cfg(debug_assertions)]
mod debug;
mod pages;
mod preferences;
mod settings;
mod window;

use adw::prelude::*;
use gtk::glib;

/// Application ID. On Wayland this is the window's app_id ("window class" in
/// KWin, `class` in Hyprland); on X11 it also becomes the WM_CLASS instance name.
pub const APP_ID: &str = "io.github.PathOfBuildingReDesign";
pub const APP_NAME: &str = "Path of Building reDESiGN";

fn main() -> glib::ExitCode {
    // Set before GTK opens a display so X11 WM_CLASS matches the app ID.
    glib::set_prgname(Some(APP_ID));
    glib::set_application_name(APP_NAME);

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        // The redesign is dark by default, whatever the desktop's preference.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        appearance::load_base_css();
        // The app icon, also found when running from the source tree
        // (installed copies live in the system icon theme).
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display)
                .add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons"));
        }
        gtk::Window::set_default_icon_name(APP_ID);
    });
    app.connect_activate(window::build);
    app.run()
}
