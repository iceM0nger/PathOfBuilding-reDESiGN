//! The Passive Tree page: the canvas plus a bottom bar with class, points,
//! search and view controls.

use super::{art, data, view::TreeView};
use crate::settings::Settings;
use adw::prelude::*;
use gtk::{gio, glib};
use std::rc::Rc;

const DEFAULT_CLASS: &str = "Sorceress";

/// The page, and its tree view when the tree loaded (for saving the view).
pub fn build(settings: &Settings) -> (gtk::Widget, Option<TreeView>) {
    let dir = crate::engine::engine_dir();
    let loaded = data::latest_version(&dir).and_then(|v| data::load(&dir, &v));
    match loaded {
        Ok(tree) => {
            let (page, view) = page(Rc::new(tree), settings);
            (page, Some(view))
        }
        Err(err) => (adw::StatusPage::builder()
            .icon_name("dialog-warning-symbolic")
            .title("Couldn't Load the Passive Tree")
            .description(format!(
                "{err}\n\nSet POB_ENGINE_DIR to the fork's src folder if it lives elsewhere."
            ))
            .build()
            .upcast(), None),
    }
}

/// Popover listing the classes of one start point, each followed by its ascendancies.
fn show_class_menu(
    view: &TreeView,
    node: usize,
    x: f64,
    y: f64,
    choose: impl Fn(&str, Option<&str>) + Clone + 'static,
) {
    let tree = view.tree();
    let (current_class, current_ascendancy) = (view.class_name(), view.ascendancy());
    let popover = gtk::Popover::new();
    popover.add_css_class("menu");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
    column.set_margin_top(4);
    column.set_margin_bottom(4);

    let row = |text: &str, indent: bool, bold: bool, current: bool| {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .hexpand(true)
            .margin_start(if indent { 18 } else { 0 })
            .build();
        if bold {
            label.add_css_class("heading");
        }
        let check = gtk::Image::from_icon_name("object-select-symbolic");
        check.set_opacity(if current { 1.0 } else { 0.0 });
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.append(&label);
        content.append(&check);
        let button = gtk::Button::builder().child(&content).build();
        button.add_css_class("flat");
        button
    };

    let classes: Vec<&String> = tree.nodes[node]
        .classes
        .iter()
        .filter(|c| tree.class_art.contains_key(*c))
        .collect();
    for (i, class) in classes.iter().enumerate() {
        if i > 0 {
            column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        let is_class = **class == current_class;
        let entries = std::iter::once(None)
            .chain(tree.class_art[*class].ascendancies.iter().map(|a| Some(a.name.clone())));
        for ascendancy in entries {
            let current = is_class && ascendancy == current_ascendancy;
            let button = match &ascendancy {
                None => row(class, false, true, current),
                Some(name) => row(name, true, false, current),
            };
            let class = String::clone(class);
            button.connect_clicked(glib::clone!(
                #[weak] popover,
                #[strong] choose,
                move |_| {
                    popover.popdown();
                    choose(&class, ascendancy.as_deref());
                }
            ));
            column.append(&button);
        }
    }

    popover.set_child(Some(&column));
    popover.set_parent(view);
    let (px, py) = view.node_position(node);
    let (px, py) = if px.is_finite() { (px, py) } else { (x, y) };
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(px as i32 - 4, py as i32 - 4, 8, 8)));
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}

/// Decodes sprites on a worker thread, then hands the textures to the view.
fn load_art(view: &TreeView, names: Vec<String>) {
    let tree = view.tree();
    let wanted = art::wanted(&tree, &names);
    let dir = art::sheet_dir(&tree);
    if wanted.is_empty() {
        return;
    }
    glib::spawn_future_local(glib::clone!(
        #[weak] view,
        async move {
            match gio::spawn_blocking(move || art::decode(&dir, wanted)).await {
                Ok(Ok(pixels)) => view.add_art(pixels),
                Ok(Err(err)) => eprintln!("Couldn't load tree art: {err}"),
                Err(_) => eprintln!("Tree art loader stopped unexpectedly"),
            }
        }
    ));
}

fn page(tree: Rc<data::Tree>, settings: &Settings) -> (gtk::Widget, TreeView) {
    let classes = tree.classes();
    let wanted_class = settings.tree_class.as_deref().unwrap_or(DEFAULT_CLASS);
    let first = classes
        .iter()
        .position(|(name, _)| name == wanted_class)
        .or_else(|| classes.iter().position(|(name, _)| name == DEFAULT_CLASS))
        .unwrap_or(0);
    let view = TreeView::new(tree.clone(), classes[first].1, &classes[first].0);
    if let Some((zoom, x, y)) = settings.tree_view {
        view.set_view(zoom, x, y);
    }
    if settings.tree_class.as_deref() == Some(classes[first].0.as_str()) {
        view.set_ascendancy(settings.tree_ascendancy.as_deref());
    }
    let mut first_art = art::base_sprites(&tree);
    first_art.extend(view.missing_class_sprite());
    load_art(&view, first_art);

    let names: Vec<&str> = classes.iter().map(|(n, _)| n.as_str()).collect();
    let class_order: Vec<String> = classes.iter().map(|(n, _)| n.clone()).collect();
    let class_picker = gtk::DropDown::from_strings(&names);
    class_picker.set_selected(first as u32);
    class_picker.set_tooltip_text(Some("Class"));

    // Ascendancy picker: "No Ascendancy" plus the current class's ascendancies.
    let art_tree = tree.clone();
    let ascendancy_names = move |class: &str| -> Vec<String> {
        art_tree.class_art
            .get(class)
            .map(|art| art.ascendancies.iter().map(|a| a.name.clone()).collect())
            .unwrap_or_default()
    };
    let ascendancy_list = gtk::StringList::new(&[]);
    let ascendancy_picker = gtk::DropDown::builder()
        .model(&ascendancy_list)
        .tooltip_text("Ascendancy")
        .build();
    let fill_ascendancies = glib::clone!(
        #[weak] ascendancy_list,
        #[weak] ascendancy_picker,
        move |names: Vec<String>, chosen: Option<String>| {
            let current: Vec<&str> =
                std::iter::once("No Ascendancy").chain(names.iter().map(String::as_str)).collect();
            ascendancy_list.splice(0, ascendancy_list.n_items(), &current);
            let index = chosen
                .and_then(|c| names.iter().position(|n| *n == c))
                .map_or(0, |i| i + 1);
            ascendancy_picker.set_selected(index as u32);
        }
    );
    fill_ascendancies(ascendancy_names(&classes[first].0), view.ascendancy());
    ascendancy_picker.connect_selected_notify(glib::clone!(
        #[weak] view,
        move |picker| {
            let name = picker
                .selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|s| s.string().to_string());
            let name = name.filter(|_| picker.selected() > 0);
            if name == view.ascendancy() {
                return;
            }
            view.set_ascendancy(name.as_deref());
            if let Some(sprite) = view.missing_class_sprite() {
                load_art(&view, vec![sprite]);
            }
        }
    ));

    class_picker.connect_selected_notify(glib::clone!(
        #[weak] view,
        move |picker| {
            if let Some((name, start)) = classes.get(picker.selected() as usize) {
                view.set_class_start(*start, name);
                fill_ascendancies(ascendancy_names(name), None);
                if let Some(sprite) = view.missing_class_sprite() {
                    load_art(&view, vec![sprite]);
                }
            }
        }
    ));

    // Clicking one of the six start points on the ring opens a menu with the
    // classes (and their ascendancies) that start there.
    view.connect_start_clicked(glib::clone!(
        #[weak] view,
        #[weak] class_picker,
        #[weak] ascendancy_picker,
        move |node, x, y| {
            let choose = glib::clone!(
                #[weak] class_picker,
                #[weak] ascendancy_picker,
                #[strong] class_order,
                move |class: &str, ascendancy: Option<&str>| {
                    let Some(index) = class_order.iter().position(|c| c == class) else { return };
                    class_picker.set_selected(index as u32);
                    // The class picker refilled the ascendancy list; pick from it.
                    let list = ascendancy_picker.model().and_downcast::<gtk::StringList>();
                    let position = ascendancy.and_then(|name| {
                        let list = list?;
                        (1..list.n_items()).find(|&i| list.string(i).as_deref() == Some(name))
                    });
                    ascendancy_picker.set_selected(position.unwrap_or(0));
                }
            );
            show_class_menu(&view, node, x, y, choose);
        }
    ));

    let points = gtk::Label::builder().css_classes(["numeric"]).build();
    let version = tree.version.replace('_', ".");
    view.connect_points_changed(glib::clone!(
        #[weak] points,
        move |n| points.set_label(&format!(
            "{n} point{} · tree {version}",
            if n == 1 { "" } else { "s" }
        ))
    ));

    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search nodes and stats")
        .width_chars(28)
        .build();
    let matches = gtk::Label::builder().css_classes(["dim-label", "numeric"]).build();
    search.connect_search_changed(glib::clone!(
        #[weak] view,
        #[weak] matches,
        move |entry| {
            let n = view.search(&entry.text());
            matches.set_label(&if entry.text().trim().chars().count() < 2 {
                String::new()
            } else {
                format!("{n} found")
            });
        }
    ));
    let search_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    search_box.append(&search);
    search_box.append(&matches);

    let button = |icon: &str, tip: &str| {
        let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).build();
        b.add_css_class("flat");
        b
    };
    let zoom_out = button("zoom-out-symbolic", "Zoom Out");
    zoom_out.connect_clicked(glib::clone!(#[weak] view, move |_| view.zoom_by(1.0 / 1.4)));
    let zoom_in = button("zoom-in-symbolic", "Zoom In");
    zoom_in.connect_clicked(glib::clone!(#[weak] view, move |_| view.zoom_by(1.4)));
    let fit = button("zoom-fit-best-symbolic", "Show Whole Tree");
    fit.connect_clicked(glib::clone!(#[weak] view, move |_| view.fit()));
    let reset = button("edit-clear-all-symbolic", "Reset Tree");
    reset.connect_clicked(glib::clone!(#[weak] view, move |_| view.reset()));

    let bar = gtk::ActionBar::new();
    bar.pack_start(&class_picker);
    bar.pack_start(&ascendancy_picker);
    bar.pack_start(&points);
    bar.set_center_widget(Some(&search_box));
    bar.pack_end(&reset);
    bar.pack_end(&fit);
    bar.pack_end(&zoom_in);
    bar.pack_end(&zoom_out);

    #[cfg(debug_assertions)]
    if let Ok(script) = std::env::var("POB_DEBUG_TREE") {
        view.debug_script(&script);
        // Show a scripted search in the search box too.
        if let Some(query) = script.split(';').find_map(|p| p.strip_prefix("search=")) {
            search.set_text(query);
        }
    }
    #[cfg(debug_assertions)]
    if std::env::var("POB_DEBUG_BENCH").is_ok() {
        glib::timeout_add_local_once(
            std::time::Duration::from_millis(2500),
            glib::clone!(#[weak] view, move || view.debug_bench()),
        );
    }
    #[cfg(debug_assertions)]
    if let Ok(class) = std::env::var("POB_DEBUG_CLASS_MENU") {
        glib::timeout_add_local_once(
            std::time::Duration::from_millis(1500),
            glib::clone!(#[weak] view, move || view.debug_click_start(&class)),
        );
        // Popovers are separate surfaces: save the menu to <snapshot>-menu.png.
        if let Ok(out) = std::env::var("POB_DEBUG_SNAPSHOT") {
            glib::timeout_add_local_once(
                std::time::Duration::from_millis(2500),
                glib::clone!(#[weak] view, move || {
                    let Some(popover) = view.first_child().and_downcast::<gtk::Popover>() else {
                        eprintln!("debug: class menu not open");
                        return;
                    };
                    // The window with the menu drawn where it opened.
                    let Some(window) = view.root().and_downcast::<gtk::Window>() else { return };
                    let (ww, wh) = (window.width() as f64, window.height() as f64);
                    let (pw, ph) = (popover.width() as f64, popover.height() as f64);
                    let anchor = popover.pointing_to().1;
                    let at = view
                        .compute_point(&window, &gtk::graphene::Point::new(
                            (anchor.x() + anchor.width() / 2) as f32,
                            (anchor.y() + anchor.height()) as f32,
                        ))
                        .unwrap_or_else(|| gtk::graphene::Point::new(0.0, 0.0));
                    let snapshot = gtk::Snapshot::new();
                    gtk::WidgetPaintable::new(Some(&window)).snapshot(&snapshot, ww, wh);
                    snapshot.translate(&gtk::graphene::Point::new(at.x() - (pw / 2.0) as f32, at.y()));
                    gtk::WidgetPaintable::new(Some(&popover)).snapshot(&snapshot, pw, ph);
                    if let (Some(node), Some(renderer)) = (snapshot.to_node(), window.renderer()) {
                        let path = out.replace(".png", "-menu.png");
                        let _ = renderer.render_texture(&node, None).save_to_png(&path);
                        eprintln!("menu saved to {path}");
                    }
                    // Then press the entry named in POB_DEBUG_CLASS_PICK.
                    if let Ok(pick) = std::env::var("POB_DEBUG_CLASS_PICK") {
                        let mut stack = vec![popover.upcast::<gtk::Widget>()];
                        while let Some(w) = stack.pop() {
                            if let Some(b) = w.downcast_ref::<gtk::Button>()
                                && let Some(label) = b.child().and_then(|c| c.first_child()).and_downcast::<gtk::Label>()
                                && label.label() == pick
                            {
                                b.emit_clicked();
                                break;
                            }
                            let mut c = w.first_child();
                            while let Some(x) = c {
                                c = x.next_sibling();
                                stack.push(x);
                            }
                        }
                    }
                }),
            );
        }
    }

    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&view);
    page.append(&bar);
    (page.upcast(), view)
}
