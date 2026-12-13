//! Static content pages for the visual test. Nothing here talks to the Lua
//! engine yet; every value on screen is placeholder data.

use adw::prelude::*;

pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
}

pub const SECTIONS: &[Section] = &[
    Section {
        id: "tree",
        title: "Passive Tree",
        icon: "view-grid-symbolic",
        description: "Allocate passives on the skill tree.",
    },
    Section {
        id: "builds",
        title: "Builds",
        icon: "folder-symbolic",
        description: "Your saved builds.",
    },
    Section {
        id: "skills",
        title: "Skills",
        icon: "starred-symbolic",
        description: "Skill gems, supports and socket groups.",
    },
    Section {
        id: "items",
        title: "Items",
        icon: "applications-games-symbolic",
        description: "Equipment slots, item sets, uniques and crafting.",
    },
    Section {
        id: "calcs",
        title: "Calculations",
        icon: "x-office-spreadsheet-symbolic",
        description: "Full stat breakdowns from the calculation engine.",
    },
    Section {
        id: "config",
        title: "Configuration",
        icon: "emblem-system-symbolic",
        description: "Enemy, buffs and conditions, generated from the engine's option list.",
    },
    Section {
        id: "notes",
        title: "Notes",
        icon: "accessories-text-editor-symbolic",
        description: "Free-form notes saved with the build.",
    },
    Section {
        id: "party",
        title: "Party",
        icon: "system-users-symbolic",
        description: "Auras and buffs from party members.",
    },
    Section {
        id: "ai",
        title: "AI Assistant",
        icon: "emoji-objects-symbolic",
        description: "Ask about your build. Answers will use numbers from the calculation engine.",
    },
];

pub fn section_page(section: &Section) -> gtk::Widget {
    match section.id {
        "builds" => builds_page(),
        _ => placeholder_page(section),
    }
}

fn placeholder_page(section: &Section) -> gtk::Widget {
    adw::StatusPage::builder()
        .icon_name(section.icon)
        .title(section.title)
        .description(format!("{}\n\nComing soon.", section.description))
        .build()
        .upcast()
}

fn action_row(title: &str, subtitle: &str, icon: &str, action: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .activatable(true)
        .action_name(action)
        .build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    row
}

fn builds_page() -> gtk::Widget {
    let page = adw::PreferencesPage::new();

    let start = adw::PreferencesGroup::builder().title("Get Started").build();
    start.add(&action_row(
        "New Build",
        "Start from a class and ascendancy",
        "document-new-symbolic",
        "win.new-build",
    ));
    start.add(&action_row(
        "Open Build File",
        "Load a .xml build from disk",
        "document-open-symbolic",
        "win.open-build",
    ));
    start.add(&action_row(
        "Import from Code",
        "Paste a share code or link",
        "edit-paste-symbolic",
        "win.import-build",
    ));
    page.add(&start);

    let badge = gtk::Label::builder()
        .label("SAMPLE DATA")
        .valign(gtk::Align::Center)
        .css_classes(["preview-badge"])
        .build();
    let recent = adw::PreferencesGroup::builder()
        .title("Recent Builds")
        .description("Placeholder entries for the visual test.")
        .header_suffix(&badge)
        .build();

    let samples = [
        ("Ice Nova", "Stormweaver", "Level 92", "1.24M DPS", "5.4k ES"),
        ("Lightning Spear", "Amazon", "Level 88", "860k DPS", "3.1k Life"),
        ("Boneshatter", "Titan", "Level 85", "640k DPS", "7.9k Life"),
        ("Raise Zombie", "Infernalist", "Level 79", "410k DPS", "4.2k Life"),
    ];
    for (skill, class, level, dps, pool) in samples {
        let row = adw::ActionRow::builder()
            .title(skill)
            .subtitle(format!("{class} · {level}"))
            .activatable(true)
            .action_name("win.open-build")
            .build();
        row.add_css_class("build-card");
        let stats = gtk::Box::new(gtk::Orientation::Vertical, 2);
        stats.set_valign(gtk::Align::Center);
        let dps = gtk::Label::builder()
            .label(dps)
            .xalign(1.0)
            .css_classes(["build-class", "numeric"])
            .build();
        let pool = gtk::Label::builder()
            .label(pool)
            .xalign(1.0)
            .css_classes(["dim-label", "caption", "numeric"])
            .build();
        stats.append(&dps);
        stats.append(&pool);
        row.add_suffix(&stats);
        recent.add(&row);
    }
    page.add(&recent);

    page.upcast()
}
