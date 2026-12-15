<p align="center">
  <img src="docs/assets/banner.svg" alt="Path of Building reDESiGN: a native GTK4 + libadwaita build planner for Path of Exile 2 on Linux" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.1.0-c9a24a?style=flat-square" alt="Version 0.1.0">
  <img src="https://img.shields.io/badge/GTK-4-4a86cf?style=flat-square&logo=gtk&logoColor=white" alt="GTK 4">
  <img src="https://img.shields.io/badge/libadwaita-1.5-3584e4?style=flat-square&logo=gnome&logoColor=white" alt="libadwaita 1.5">
  <img src="https://img.shields.io/badge/Rust-2024-b7410e?style=flat-square&logo=rust&logoColor=white" alt="Rust 2024">
  <img src="https://img.shields.io/badge/platform-Linux-333?style=flat-square&logo=linux&logoColor=white" alt="Linux">
</p>

**Path of Building reDESiGN** is a Linux-native take on
[Path of Building](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2)
for Path of Exile 2. It rebuilds the interface from scratch in GTK4 and
libadwaita, and it uses the community's Lua calculation engine and game data
untouched, so new skills, items and tree versions keep working as upstream
publishes them.

The project rests on three ideas:

- **Redesign**: a modern, native desktop app that's dark, fast and fits your
  Linux desktop.
- **Enhanced features**: more than a port, with quality-of-life features
  PoB doesn't have.
- **AI assistant**: build help powered by Claude that takes its numbers from
  the real calculation engine and never guesses them.

<p align="center">
  <img src="docs/screenshots/passive-tree.png" alt="Passive tree with an allocated path toward a keystone, Stormweaver portrait in the centre" width="100%">
</p>

> [!NOTE]
> Early development. The passive tree works today. Builds, calculations and
> the AI assistant are on the way; [FEATURES.md](FEATURES.md) shows what's
> ready.

## Features

### A passive tree that feels like the game

The tree is read directly from upstream's tree data and drawn with the game's
own art: node icons and frames, class and ascendancy portraits, and the ornate
centre ring. Map-style tile rendering keeps panning and zooming at about 4 ms
per frame.

- Click to allocate along the shortest path. The tooltip shows the point cost
  before you commit.
- Click an allocated node to remove it, together with everything that depended
  on it.
- Hover any node for its stats, plus a preview of the path to it.
- Search names and stats; matches light up across the whole tree.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/class-menu.png" alt="Menu on a start point listing Duelist and Mercenary with their ascendancies"></td>
    <td width="50%"><img src="docs/screenshots/search.png" alt="Whole tree with 141 nodes matching a search for lightning"></td>
  </tr>
  <tr>
    <td><b>Pick a class from the ring.</b> Each of the six start points lists
    the two classes that begin there, with their ascendancies.</td>
    <td><b>Search the whole tree.</b> Typing "lightning" finds 141 nodes,
    highlighted at any zoom.</td>
  </tr>
</table>

### At home on your desktop

<img src="docs/screenshots/blur-help.png" alt="Settings: Blur Help page listing the window's app ID and class names with copy buttons" width="100%">

- **Translucent window and blur**: set the opacity, then follow the built-in
  Blur Help. It shows this window's app ID and WM_CLASS names with copy
  buttons, plus steps for KDE (Better Blur), Hyprland, GNOME (Blur my Shell)
  and Picom.
- **Dark theme** by default, designed dark-first.
- **Picks up where you left off**: window size, tree zoom and position, class
  and ascendancy all come back at the next launch.
- **Desktop integration**: app icon, launcher entry and a one-command install
  for your user account.

See **[FEATURES.md](FEATURES.md)** for every feature, its status and the
release that brought it.

## Install

You need Rust, GTK 4.14+, libadwaita 1.5+ and a C compiler (LuaJIT is built
from source). On Arch / CachyOS:

```bash
pala -S --needed base-devel rust gtk4 libadwaita git
```

Then clone the repository with its submodule (the Path of Building engine and
data) and install:

```bash
git clone --recurse-submodules https://github.com/iceM0nger/PathOfBuilding-reDESiGN.git
```

```bash
cd PathOfBuilding-reDESiGN && scripts/install.sh
```

This builds a release binary and installs it, the launcher entry and the
icon into `~/.local`. "Path of Building reDESiGN" then appears in your app
launcher. The app reads the engine from the cloned repository, so keep it
where it is.

To remove it:

```bash
scripts/install.sh --uninstall
```

### Run from source

```bash
cd app && cargo run
```

## Updating game data

All game data (skills, items, mods, passive tree versions) comes from the
upstream Path of Building repository, linked as a git submodule. To move to
the latest upstream version:

```bash
git submodule update --remote fork/PathOfBuilding-PoE2
```

Then run the app to check the tree loads, and commit the new submodule
version. To use an engine somewhere else, set `POB_ENGINE_DIR` to its `src`
folder.

## Project layout

```
app/                    Rust + GTK4 application
  src/tree/             passive tree: data loading, art, tiles, canvas
  data/                 desktop launcher and app icon
fork/PathOfBuilding-PoE2/   upstream engine and data (git submodule, untouched)
docs/                   banner and screenshots for this page
scripts/install.sh      per-user install / uninstall
scripts/release.sh      cut a release (version, changelog, features log, tag)
CHANGELOG.md            what changed in each release
FEATURES.md             every feature, its status and the release it came in
```

## Releases

Each release updates the changelog, the features log and the version in one
step:

1. While you work, add changes under **Unreleased** in
   [CHANGELOG.md](CHANGELOG.md), and add or update rows in
   [FEATURES.md](FEATURES.md). Mark finished features `next`.
2. Run `scripts/release.sh X.Y.Z`. It sets the version in `app/Cargo.toml`,
   turns **Unreleased** into the dated release, stamps `next` features with
   the version, updates the badge above, then commits and tags `vX.Y.Z`.
3. Push with `git push --follow-tags`.

## Authors

Path of Building reDESiGN is made by **[iceM0nger](https://github.com/iceM0nger)**
together with **Claude** (Anthropic). The app's design, code, icon and artwork
are our own work.

## Thanks

- Thanks to the **[Path of Building Community](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2)**
  for the calculation engine and game data this app is built on. They're used
  unchanged, as a git submodule, under their own MIT license.
- Path of Exile, its art and its assets belong to
  [Grinding Gear Games](https://www.grindinggear.com/). This project isn't
  affiliated with or endorsed by Grinding Gear Games.

## License

[MIT](LICENSE) © 2026 iceM0nger and Claude
