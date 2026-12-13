//! Settings dialog: window opacity, and the window class names to use in
//! compositor blur rules.

use crate::{APP_ID, APP_NAME, appearance, settings};
use crate::settings::Settings;
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

pub fn present(window: &adw::ApplicationWindow, settings: &Rc<RefCell<Settings>>) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Settings")
        .search_enabled(false)
        .build();

    let help_page = blur_help_page(&dialog, window);
    dialog.add(&appearance_page(&dialog, &help_page, settings));
    dialog.add(&help_page);

    #[cfg(debug_assertions)]
    if std::env::var("POB_DEBUG_PREFS_PAGE").as_deref() == Ok("blur") {
        dialog.set_visible_page(&help_page);
    }

    let settings = settings.clone();
    dialog.connect_closed(move |_| settings.borrow().save());
    dialog.present(Some(window));
}

// ---------------------------------------------------------------- Appearance

fn appearance_page(
    dialog: &adw::PreferencesDialog,
    help_page: &adw::PreferencesPage,
    settings: &Rc<RefCell<Settings>>,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Appearance")
        .icon_name("preferences-desktop-appearance-symbolic")
        .build();

    let group = adw::PreferencesGroup::builder()
        .title("Window")
        .description("Lower opacity lets the desktop show through the window background. Text and controls stay fully visible.")
        .build();

    let scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        settings::MIN_OPACITY,
        settings::MAX_OPACITY,
        0.01,
    );
    scale.set_value(settings.borrow().opacity);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk::PositionType::Right);
    scale.set_width_request(240);
    scale.set_valign(gtk::Align::Center);
    scale.add_css_class("opacity-scale");
    scale.set_format_value_func(|_, value| format!("{:.0}%", value * 100.0));
    scale.update_property(&[gtk::accessible::Property::Label("Window opacity")]);

    scale.connect_value_changed(glib::clone!(
        #[strong] settings,
        move |scale| {
            let value = scale.value();
            settings.borrow_mut().opacity = value;
            appearance::apply_opacity(value);
        }
    ));

    let reset = gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text("Reset to 100%")
        .valign(gtk::Align::Center)
        .build();
    reset.add_css_class("flat");
    reset.connect_clicked(glib::clone!(
        #[weak] scale,
        move |_| scale.set_value(settings::MAX_OPACITY)
    ));

    let row = adw::ActionRow::builder()
        .title("Opacity")
        .subtitle("Background of the main window")
        .build();
    row.add_suffix(&scale);
    row.add_suffix(&reset);
    group.add(&row);

    let blur_row = adw::ActionRow::builder()
        .title("Blur")
        .subtitle("Your desktop's compositor does the blurring. It needs this window's class name in its blur rules.")
        .activatable(true)
        .build();
    blur_row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    blur_row.connect_activated(glib::clone!(
        #[weak] dialog,
        #[weak] help_page,
        move |_| dialog.set_visible_page(&help_page)
    ));
    group.add(&blur_row);

    page.add(&group);
    page
}

// ----------------------------------------------------------------- Blur help

/// What the running window reports to the compositor.
struct WindowIdentity {
    backend: &'static str,
    desktop: String,
    app_id: String,
    wm_instance: String,
    wm_class: String,
}

impl WindowIdentity {
    fn detect(window: &adw::ApplicationWindow) -> Self {
        let backend = match WidgetExt::display(window).type_().name() {
            "GdkWaylandDisplay" => "Wayland",
            "GdkX11Display" => "X11",
            _ => "Unknown",
        };
        let prgname = glib::prgname().map(|s| s.to_string()).unwrap_or_else(|| APP_ID.into());
        // GTK's X11 backend uses the program name for the WM_CLASS instance
        // and the same name with its first letter capitalized for the class.
        let mut chars = prgname.chars();
        let wm_class = chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
        Self {
            backend,
            desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Unknown".into()),
            app_id: APP_ID.into(),
            wm_instance: prgname,
            wm_class,
        }
    }

    /// The name compositors match on for this session.
    fn class_for_rules(&self) -> &str {
        if self.backend == "X11" { &self.wm_class } else { &self.app_id }
    }
}

fn blur_help_page(
    dialog: &adw::PreferencesDialog,
    window: &adw::ApplicationWindow,
) -> adw::PreferencesPage {
    let id = WindowIdentity::detect(window);
    let page = adw::PreferencesPage::builder()
        .title("Blur Help")
        .icon_name("help-about-symbolic")
        .build();

    // This window's names.
    let names = adw::PreferencesGroup::builder()
        .title("This Window")
        .description("Use these names in your compositor's window rules or blur settings.")
        .build();
    names.add(&info_row("Session", &format!("{} on {}", id.backend, id.desktop), None));
    names.add(&info_row("Wayland app ID", &id.app_id, Some(dialog)));
    names.add(&info_row("X11 WM_CLASS instance", &id.wm_instance, Some(dialog)));
    names.add(&info_row("X11 WM_CLASS class", &id.wm_class, Some(dialog)));
    names.add(&info_row("Window title", APP_NAME, Some(dialog)));
    page.add(&names);

    // Per-compositor recipes; the one for the current desktop starts open.
    let recipes = adw::PreferencesGroup::builder()
        .title("Setup by Desktop")
        .description("Make the window translucent in Appearance first; blur only shows through a see-through background.")
        .build();
    let desktop = id.desktop.to_lowercase();
    let class = id.class_for_rules();

    recipes.add(&recipe(
        dialog,
        "KDE Plasma (KWin)",
        desktop.contains("kde"),
        "KWin blurs a window only when the app asks for it or an effect forces it.\n\n\
         1. Install a blur effect that works by window class, such as Better Blur.\n\
         2. System Settings › Desktop Effects › Better Blur › Configure.\n\
         3. Add this class to its window class list:",
        class,
    ));
    recipes.add(&recipe(
        dialog,
        "Hyprland",
        desktop.contains("hyprland"),
        "Hyprland blurs translucent windows when blur is on. In hyprland.conf \
         (newer Hyprland versions may use a different rule syntax; check the wiki):",
        &format!(
            "decoration {{\n    blur {{\n        enabled = true\n    }}\n}}\n\n\
             windowrule = opacity 0.95 0.85, class:^({class})$"
        ),
    ));
    recipes.add(&recipe(
        dialog,
        "GNOME",
        desktop.contains("gnome"),
        "GNOME doesn't blur app windows by itself. With the Blur my Shell extension:\n\
         Applications › turn on Blur, then add this name to the whitelist:",
        class,
    ));
    recipes.add(&recipe(
        dialog,
        "Picom (X11)",
        id.backend == "X11" && !desktop.contains("kde") && !desktop.contains("gnome"),
        "In picom.conf (picom v12 rule syntax):",
        &format!(
            "blur-method = \"dual_kawase\";\nblur-strength = 5;\n\n\
             rules = (\n  {{ match = \"class_g = '{}'\"; blur-background = true; }},\n);",
            id.wm_class
        ),
    ));
    page.add(&recipes);

    page
}

fn info_row(title: &str, value: &str, copy_toasts: Option<&adw::PreferencesDialog>) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(value)
        .subtitle_selectable(true)
        .build();
    row.add_css_class("property");
    if let Some(dialog) = copy_toasts {
        row.add_suffix(&copy_button(dialog, value));
    }
    row
}

fn recipe(
    dialog: &adw::PreferencesDialog,
    title: &str,
    expanded: bool,
    explanation: &str,
    snippet: &str,
) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::builder()
        .title(title)
        .expanded(expanded)
        .build();
    if expanded {
        row.set_subtitle("Your current desktop");
    }

    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    body.append(
        &gtk::Label::builder()
            .label(explanation)
            .wrap(true)
            .xalign(0.0)
            .build(),
    );

    let code = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    code.append(
        &gtk::Label::builder()
            .label(snippet)
            .selectable(true)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["snippet"])
            .build(),
    );
    let copy = copy_button(dialog, snippet);
    copy.set_valign(gtk::Align::Start);
    code.append(&copy);
    body.append(&code);

    row.add_row(&gtk::ListBoxRow::builder().activatable(false).child(&body).build());
    row
}

fn copy_button(dialog: &adw::PreferencesDialog, text: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text("Copy")
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("flat");
    let text = text.to_owned();
    button.connect_clicked(glib::clone!(
        #[weak] dialog,
        move |button| {
            button.clipboard().set_text(&text);
            dialog.add_toast(adw::Toast::new("Copied"));
        }
    ));
    button
}
