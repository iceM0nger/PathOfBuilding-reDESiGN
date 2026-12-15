# Features

Every feature of Path of Building reDESiGN, what state it's in, and the
release that brought it. For the full history of changes, see
[CHANGELOG.md](CHANGELOG.md).

**Status:** ✅ available · 🚧 in progress · 🗺️ planned

**Since** is the first release with the feature. `next` means it's done and
ships in the next release; `scripts/release.sh` replaces it with the version
number when a release is made.

## Passive tree

| Feature | Status | Since |
|---|---|---|
| Native tree view, read straight from upstream tree data | ✅ | 0.1.0 |
| Pan, scroll-wheel zoom and pinch zoom | ✅ | 0.1.0 |
| Smooth rendering with map-style tiles (about 4 ms per frame) | ✅ | 0.1.0 |
| Click to allocate along the shortest path, with point cost | ✅ | 0.1.0 |
| Click to remove a node and the nodes that depend on it | ✅ | 0.1.0 |
| Hover path preview and node tooltips | ✅ | 0.1.0 |
| Node search with highlighted matches | ✅ | 0.1.0 |
| Game art: node icons, frames, background, class ring | ✅ | 0.1.0 |
| Class portraits and ascendancy portraits | ✅ | 0.1.0 |
| Click a start point on the ring to pick class and ascendancy | ✅ | 0.1.0 |
| Notable glows and glowing allocated paths, as in the game | 🗺️ | |
| Ascendancy trees | 🗺️ | |
| Jewel sockets with jewels | 🗺️ | |
| Weapon-set passive points | 🗺️ | |

## Builds

| Feature | Status | Since |
|---|---|---|
| Builds page layout (sample data only) | 🚧 | |
| New build from class and ascendancy | 🗺️ | |
| Open and save PoB build files (.xml) | 🗺️ | |
| Import and export share codes and links | 🗺️ | |

## Calculations

| Feature | Status | Since |
|---|---|---|
| Upstream Lua engine, used untouched (git submodule) | ✅ | 0.1.0 |
| Live damage and defence numbers while editing | 🗺️ | |
| Skills, items and configuration pages | 🗺️ | |

## AI assistant

| Feature | Status | Since |
|---|---|---|
| Build assistant powered by Claude, using numbers from the engine | 🗺️ | |

## Desktop and appearance

| Feature | Status | Since |
|---|---|---|
| GTK4 + libadwaita interface with a collapsible sidebar | ✅ | 0.1.0 |
| Dark theme by default | ✅ | 0.1.0 |
| Window opacity slider | ✅ | 0.1.0 |
| Blur help with the window's class names for each desktop | ✅ | 0.1.0 |
| Remembers window size, tree view, class and ascendancy | ✅ | 0.1.0 |
| App icon, desktop launcher and per-user install script | ✅ | next |
