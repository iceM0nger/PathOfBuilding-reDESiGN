//! Style sheets: the static base CSS and the generated window-opacity CSS.

use gtk::gdk;
use std::cell::OnceCell;

thread_local! {
    static OPACITY_PROVIDER: OnceCell<gtk::CssProvider> = const { OnceCell::new() };
}

fn display() -> gdk::Display {
    gdk::Display::default().expect("no display to attach styles to")
}

pub fn load_base_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &display(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// Makes the main window's own backgrounds translucent. Text, icons and
/// cards keep full opacity; the compositor decides whether to blur what is
/// behind the window.
pub fn apply_opacity(opacity: f64) {
    let css = if opacity >= 0.999 {
        String::new()
    } else {
        let a = format!("{opacity:.3}");
        // The window itself goes clear and each pane paints its own
        // translucent background, so the sidebar doesn't stack on top of
        // the window color and end up darker than the content.
        format!(
            "window.pob-main.background {{ background-color: transparent; }}\n\
             window.pob-main .pob-content {{ background-color: alpha(@window_bg_color, {a}); }}\n\
             window.pob-main .sidebar-pane {{ background-color: alpha(@sidebar_bg_color, {a}); }}\n\
             window.pob-main .sidebar-pane:backdrop {{ background-color: alpha(@sidebar_backdrop_color, {a}); }}\n\
             window.pob-main headerbar {{ background-color: transparent; }}\n"
        )
    };
    OPACITY_PROVIDER.with(|cell| {
        let provider = cell.get_or_init(|| {
            let provider = gtk::CssProvider::new();
            gtk::style_context_add_provider_for_display(
                &display(),
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
            provider
        });
        provider.load_from_string(&css);
    });
}
