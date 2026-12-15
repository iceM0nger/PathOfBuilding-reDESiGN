# Changelog

All notable changes to Path of Building reDESiGN are listed here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/). The version
matches `version` in `app/Cargo.toml`.

## Unreleased

### Added

- App icon, desktop launcher entry (`io.github.PathOfBuildingReDesign.desktop`)
  and `scripts/install.sh` for a per-user install and uninstall.
- The window and About dialog use the new app icon.
- New README with banner, screenshots and feature overview.
- FEATURES.md: every feature with its status and the release that brought it.
- `scripts/release.sh`: sets the version, dates the changelog, stamps new
  features and tags the release in one step.
- MIT LICENSE. The project is by iceM0nger and Claude; Path of Building's
  engine and data keep their own license.
- About dialog: authors, a link to this project's repository, an issue link,
  and acknowledgements for the Path of Building Community.

## 0.1.0 - 2026-12-14

First working version of the GTK4 + libadwaita front end for Path of Building
(PoE2) on Linux. The upstream Lua engine and data are used untouched, through
the `fork/PathOfBuilding-PoE2` submodule.

### Added

- **Main window**: libadwaita sidebar with Passive Tree, Builds, Skills, Items,
  Calculations, Configuration, Notes, Party and AI Assistant sections. The
  sidebar collapses on narrow windows.
- **Builds page** with Get Started actions and sample recent builds (new, open
  and import aren't working yet).
- **Settings**:
  - Window opacity slider (40–100%), applied live.
  - Blur help page: shows the window's class name and backend, with
    copy-ready steps for KDE (Better Blur), Hyprland, GNOME (Blur my Shell)
    and Picom.
- **Dark theme** on by default.
- **Passive tree** as the main page, read straight from the upstream tree data
  (currently tree 1.0):
  - Pan by dragging, zoom with the scroll wheel or pinch, and see node details
    in tooltips.
  - Click to allocate along the shortest path. Click an allocated node to
    remove it and the nodes that depend on it. Hovering shows a path preview
    and its point cost.
  - Node search with highlighted matches.
  - Real game art: node icons and frames, the tiled background, and the centre
    ring with the class portrait.
  - Ascendancy picker; choosing an ascendancy swaps the centre portrait to its
    art (27 ascendancies).
  - Clicking one of the six start points on the ring opens a menu with the
    classes that start there and their ascendancies.
- **Remembered between launches**: window size, maximized state, tree zoom and
  position, class and ascendancy.
- **Developer tools** (debug builds only): a self-snapshot tool and a frame
  timing benchmark, driven by `POB_DEBUG_*` environment variables.

### Changed

- The tree is now drawn from cached map-style tiles, rendered on background
  threads, plus ready-made smaller copies of each image. Zooming and panning
  dropped from 93–414 ms per frame to about 4 ms.
- Debug builds use light optimisation (`opt-level = 1`) so `cargo run` stays
  responsive.

### Fixed

- The main window background was see-through even at 100% opacity.
- The sidebar stayed almost opaque when opacity was lowered.
- Tree art was drawn at half size, which left a gap between the class ring and
  the tree.

