//! Main window: sidebar navigation, static content pages and the primary menu.

use crate::{APP_NAME, appearance, pages, preferences, settings::Settings};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

pub fn build(app: &adw::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let settings = Rc::new(RefCell::new(Settings::load()));
    appearance::apply_opacity(settings.borrow().opacity);

    // Content side: one stack page per section, inside a toast overlay.
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();
    let mut tree_view = None;
    for section in pages::SECTIONS {
        let page = if section.id == "tree" {
            let (page, view) = crate::tree::page::build(&settings.borrow());
            tree_view = view;
            page
        } else {
            pages::section_page(section)
        };
        stack.add_named(&page, Some(section.id));
    }
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&stack));

    let content_view = adw::ToolbarView::new();
    content_view.add_top_bar(&adw::HeaderBar::new());
    content_view.set_content(Some(&toasts));
    let content_page = adw::NavigationPage::builder()
        .title(pages::SECTIONS[0].title)
        .tag("content")
        .child(&content_view)
        .build();
    // add_css_class keeps the widget's default classes; the builder's
    // css_classes() would replace them (and drop the window background).
    content_page.add_css_class("pob-content");

    // Sidebar side: the section list and the primary menu.
    let list = gtk::ListBox::builder()
        .css_classes(["navigation-sidebar"])
        .selection_mode(gtk::SelectionMode::Single)
        .build();
    for section in pages::SECTIONS {
        list.append(&sidebar_row(section));
    }

    let sidebar_header = adw::HeaderBar::new();
    sidebar_header.pack_end(&primary_menu_button());
    let sidebar_view = adw::ToolbarView::new();
    sidebar_view.add_top_bar(&sidebar_header);
    sidebar_view.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build(),
    ));
    let sidebar_page = adw::NavigationPage::builder()
        .title("PoB reDESiGN")
        .child(&sidebar_view)
        .build();

    let split = adw::NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&content_page)
        .min_sidebar_width(220.0)
        .max_sidebar_width(280.0)
        .build();

    list.connect_row_selected(glib::clone!(
        #[weak] stack,
        #[weak] content_page,
        #[weak] split,
        move |_, row| {
            let Some(row) = row else { return };
            let section = &pages::SECTIONS[row.index() as usize];
            stack.set_visible_child_name(section.id);
            content_page.set_title(section.title);
            split.set_show_content(true);
        }
    ));
    list.select_row(list.row_at_index(0).as_ref());

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .default_width(settings.borrow().window_width)
        .default_height(settings.borrow().window_height)
        .maximized(settings.borrow().maximized)
        .width_request(360)
        .height_request(400)
        .content(&split)
        .build();
    window.add_css_class("pob-main");

    // Remember the window size and the tree view for next time.
    window.connect_close_request(glib::clone!(
        #[strong] settings,
        move |window| {
            let mut s = settings.borrow_mut();
            let (w, h) = window.default_size();
            (s.window_width, s.window_height) = (w, h);
            s.maximized = window.is_maximized();
            if let Some(view) = &tree_view {
                s.tree_view = Some(view.view_state());
                s.tree_class = Some(view.class_name());
                s.tree_ascendancy = view.ascendancy();
            }
            s.save();
            glib::Propagation::Proceed
        }
    ));

    let breakpoint = adw::Breakpoint::new(
        adw::BreakpointCondition::parse("max-width: 640sp").expect("valid breakpoint"),
    );
    breakpoint.add_setter(&split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(breakpoint);

    add_actions(&window, &toasts, &settings);
    app.set_accels_for_action("win.preferences", &["<Control>comma"]);
    app.set_accels_for_action("win.new-build", &["<Control>n"]);
    app.set_accels_for_action("win.open-build", &["<Control>o"]);
    app.set_accels_for_action("window.close", &["<Control>w"]);

    window.present();

    #[cfg(debug_assertions)]
    crate::debug::schedule(&window, &list);
}

fn sidebar_row(section: &pages::Section) -> gtk::ListBoxRow {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();
    content.append(&gtk::Image::from_icon_name(section.icon));
    content.append(&gtk::Label::builder().label(section.title).xalign(0.0).build());
    gtk::ListBoxRow::builder().child(&content).build()
}

fn primary_menu_button() -> gtk::MenuButton {
    let builds = gio::Menu::new();
    builds.append(Some("_New Build"), Some("win.new-build"));
    builds.append(Some("_Open Build…"), Some("win.open-build"));
    builds.append(Some("_Import from Code…"), Some("win.import-build"));

    let app_section = gio::Menu::new();
    app_section.append(Some("_Settings"), Some("win.preferences"));
    app_section.append(Some("_About PoB reDESiGN"), Some("win.about"));

    let menu = gio::Menu::new();
    menu.append_section(None, &builds);
    menu.append_section(None, &app_section);

    gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Main Menu")
        .primary(true)
        .menu_model(&menu)
        .build()
}

fn add_actions(
    window: &adw::ApplicationWindow,
    toasts: &adw::ToastOverlay,
    settings: &Rc<RefCell<Settings>>,
) {
    // Static entries: they only announce that the feature isn't wired yet.
    let not_ready = |name: &'static str, label: &'static str| {
        let toasts = toasts.clone();
        gio::ActionEntry::builder(name)
            .activate(move |_: &adw::ApplicationWindow, _, _| {
                toasts.add_toast(adw::Toast::new(&format!("{label} isn't available yet")));
            })
            .build()
    };

    let preferences = {
        let settings = settings.clone();
        gio::ActionEntry::builder("preferences")
            .activate(move |window: &adw::ApplicationWindow, _, _| {
                preferences::present(window, &settings);
            })
            .build()
    };

    let about = gio::ActionEntry::builder("about")
        .activate(|window: &adw::ApplicationWindow, _, _| {
            let about = adw::AboutDialog::builder()
                .application_name(APP_NAME)
                .application_icon(crate::APP_ID)
                .version(env!("CARGO_PKG_VERSION"))
                .comments(
                    "A Linux redesign of Path of Building for Path of Exile 2, \
                     built with GTK4 and libadwaita.\n\nThe calculation engine and \
                     game data come from the Path of Building Community.",
                )
                .developer_name("iceM0nger & Claude")
                .developers(["iceM0nger https://github.com/iceM0nger", "Claude (Anthropic)"])
                .designers(["iceM0nger", "Claude (Anthropic)"])
                .website("https://github.com/iceM0nger/PathOfBuilding-reDESiGN")
                .issue_url("https://github.com/iceM0nger/PathOfBuilding-reDESiGN/issues")
                .copyright("© 2026 iceM0nger and Claude")
                .license_type(gtk::License::MitX11)
                .build();
            about.add_acknowledgement_section(
                Some("Calculation engine and game data"),
                &["Path of Building Community https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2"],
            );
            about.add_legal_section(
                "Path of Exile",
                Some("© Grinding Gear Games"),
                gtk::License::Custom,
                Some("Path of Exile art and assets belong to Grinding Gear Games. \
                      This project isn't affiliated with or endorsed by Grinding Gear Games."),
            );
            about.present(Some(window));
        })
        .build();

    window.add_action_entries([
        not_ready("new-build", "New Build"),
        not_ready("open-build", "Opening builds"),
        not_ready("import-build", "Import from code"),
        preferences,
        about,
    ]);
}
