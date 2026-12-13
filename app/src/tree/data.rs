//! Passive tree data, read from the fork's `TreeData/<version>/tree.lua` with
//! embedded LuaJIT. Node positions and connector shapes follow the same rules
//! as upstream `Classes/PassiveTree.lua` (ProcessNode / BuildConnector).

use mlua::{Lua, Table, Value};
use std::collections::{HashMap, VecDeque};
use std::f64::consts::PI;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Normal,
    Attribute,
    Notable,
    Keystone,
    Socket,
    ClassStart,
}

impl NodeKind {
    pub fn label(self) -> &'static str {
        match self {
            NodeKind::Normal => "Passive",
            NodeKind::Attribute => "Attribute",
            NodeKind::Notable => "Notable",
            NodeKind::Keystone => "Keystone",
            NodeKind::Socket => "Jewel Socket",
            NodeKind::ClassStart => "Class Start",
        }
    }

    /// Icon and frame half-widths in tree units, from upstream `GetNodeTargetSize`
    /// (upstream's `DrawAsset` draws every size as a half-width).
    pub fn art_size(self) -> (f64, f64) {
        match self {
            NodeKind::Normal | NodeKind::Attribute => (37.0, 54.0),
            NodeKind::Notable => (54.0, 80.0),
            NodeKind::Keystone => (82.0, 120.0),
            NodeKind::Socket => (76.0, 76.0),
            NodeKind::ClassStart => (0.0, 0.0),
        }
    }

    /// Drawn radius in tree units.
    pub fn radius(self) -> f64 {
        match self {
            NodeKind::Normal => 34.0,
            NodeKind::Attribute => 30.0,
            NodeKind::Notable => 52.0,
            NodeKind::Keystone => 80.0,
            NodeKind::Socket => 60.0,
            NodeKind::ClassStart => 90.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: u32,
    pub name: String,
    pub stats: Vec<String>,
    pub flavour: Option<String>,
    pub kind: NodeKind,
    pub x: f64,
    pub y: f64,
    /// Class names that start here (class start nodes only).
    pub classes: Vec<String>,
    /// Sprite name of the icon in `skills.webp`.
    pub icon: String,
    /// Frame sprites for this node, when it differs from its kind's default.
    pub overlay: Option<Overlay>,
}

/// Frame sprite names for the three node states.
#[derive(Debug, Clone)]
pub struct Overlay {
    pub alloc: String,
    pub path: String,
    pub unalloc: String,
}

/// A rectangle inside one of the `TreeData/<version>/*.webp` sheets.
#[derive(Debug, Clone)]
pub struct Sprite {
    pub sheet: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Centre artwork for a class: portrait plus the ring frame around it.
#[derive(Debug, Clone)]
pub struct ClassArt {
    pub image: String,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub ring: f64,
    pub active: f64,
    /// Ascendancies in tree order; each has its own portrait.
    pub ascendancies: Vec<Ascendancy>,
}

#[derive(Debug, Clone)]
pub struct Ascendancy {
    pub name: String,
    pub image: String,
}

#[derive(Debug, Clone, Copy)]
pub enum EdgeShape {
    Line,
    /// Arc around (cx, cy) with radius r, drawn from node `a` to node `b`.
    /// `clockwise` is the on-screen direction (y grows downwards).
    Arc { r: f64, clockwise: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub shape: EdgeShape,
}

pub struct Tree {
    pub version: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Neighbours by node index, for path finding.
    pub adjacency: Vec<Vec<usize>>,
    /// (min_x, min_y, max_x, max_y) over all nodes.
    pub bounds: (f64, f64, f64, f64),
    /// Every sprite in every sheet, by sprite name.
    pub sprites: HashMap<String, Sprite>,
    /// Default frames by node kind.
    pub overlays: HashMap<NodeKind, Overlay>,
    /// Centre artwork by class name.
    pub class_art: HashMap<String, ClassArt>,
}

type Result<T> = std::result::Result<T, String>;

fn lua_err(context: &str) -> impl Fn(mlua::Error) -> String + '_ {
    move |e| format!("{context}: {e}")
}

/// Latest tree version according to the fork's `GameVersions.lua`.
pub fn latest_version(engine_dir: &Path) -> Result<String> {
    let path = engine_dir.join("GameVersions.lua");
    let src = std::fs::read_to_string(&path)
        .map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    let lua = Lua::new();
    lua.load(&src)
        .set_name("GameVersions.lua")
        .exec()
        .map_err(lua_err("GameVersions.lua"))?;
    lua.globals()
        .get::<String>("latestTreeVersion")
        .map_err(lua_err("latestTreeVersion"))
}

pub fn load(engine_dir: &Path, version: &str) -> Result<Tree> {
    let path = engine_dir.join("TreeData").join(version).join("tree.lua");
    let src = std::fs::read_to_string(&path)
        .map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    let lua = Lua::new();
    let root: Table = lua
        .load(&src)
        .set_name("tree.lua")
        .eval()
        .map_err(lua_err("tree.lua"))?;

    let constants: Table = root.get("constants").map_err(lua_err("constants"))?;
    let radii: Vec<f64> = seq(&constants.get::<Table>("orbitRadii").map_err(lua_err("orbitRadii"))?)?;
    let angles_by_orbit: Vec<Vec<f64>> = {
        let t: Table = constants.get("orbitAnglesByOrbit").map_err(lua_err("orbitAnglesByOrbit"))?;
        let mut out = Vec::new();
        for value in t.sequence_values::<Table>() {
            out.push(seq(&value.map_err(lua_err("orbit angles"))?)?);
        }
        out
    };

    // Group centres.
    let mut groups: HashMap<i64, (f64, f64)> = HashMap::new();
    for pair in root.get::<Table>("groups").map_err(lua_err("groups"))?.pairs::<i64, Table>() {
        let (id, g) = pair.map_err(lua_err("group"))?;
        let x: f64 = g.get("x").map_err(lua_err("group x"))?;
        let y: f64 = g.get("y").map_err(lua_err("group y"))?;
        groups.insert(id, (x, y));
    }

    struct Raw {
        group: i64,
        orbit: usize,
        angle: f64,
        connections: Vec<(u32, i64)>,
    }

    let mut nodes = Vec::new();
    let mut raws = Vec::new();
    let mut index: HashMap<u32, usize> = HashMap::new();

    for pair in root.get::<Table>("nodes").map_err(lua_err("nodes"))?.pairs::<i64, Table>() {
        let (_, n) = pair.map_err(lua_err("node"))?;
        // The first version only shows the shared tree: ascendancies and
        // decorative image-only nodes are left out.
        if has(&n, "ascendancyName") || flag(&n, "isOnlyImage") {
            continue;
        }
        let group: i64 = n.get::<Option<i64>>("group").ok().flatten().unwrap_or(-1);
        let Some(&(gx, gy)) = groups.get(&group) else { continue };

        let id: u32 = n.get("skill").map_err(lua_err("node skill"))?;
        let orbit = n.get::<Option<usize>>("orbit").ok().flatten().unwrap_or(0);
        let orbit_index = n.get::<Option<usize>>("orbitIndex").ok().flatten().unwrap_or(0);
        let angle = angles_by_orbit
            .get(orbit)
            .and_then(|a| a.get(orbit_index))
            .copied()
            .unwrap_or(0.0);
        let r = radii.get(orbit).copied().unwrap_or(0.0);

        let classes: Vec<String> = match n.get::<Option<Table>>("classesStart").ok().flatten() {
            Some(t) => t.sequence_values::<String>().filter_map(|v| v.ok()).collect(),
            None => Vec::new(),
        };
        let kind = if !classes.is_empty() {
            NodeKind::ClassStart
        } else if flag(&n, "isJewelSocket") {
            NodeKind::Socket
        } else if flag(&n, "isKeystone") {
            NodeKind::Keystone
        } else if flag(&n, "isNotable") {
            NodeKind::Notable
        } else if flag(&n, "isAttribute") {
            NodeKind::Attribute
        } else {
            NodeKind::Normal
        };

        let stats = match n.get::<Option<Table>>("stats").ok().flatten() {
            Some(t) => t.sequence_values::<String>().filter_map(|v| v.ok()).collect(),
            None => Vec::new(),
        };
        let mut connections = Vec::new();
        if let Some(t) = n.get::<Option<Table>>("connections").ok().flatten() {
            for c in t.sequence_values::<Table>().filter_map(|v| v.ok()) {
                if let Ok(other) = c.get::<u32>("id") {
                    connections.push((other, c.get::<Option<i64>>("orbit").ok().flatten().unwrap_or(0)));
                }
            }
        }

        index.insert(id, nodes.len());
        nodes.push(Node {
            id,
            name: n.get::<Option<String>>("name").ok().flatten().unwrap_or_default(),
            stats,
            flavour: n.get::<Option<String>>("flavourText").ok().flatten(),
            kind,
            x: gx + angle.sin() * r,
            y: gy - angle.cos() * r,
            classes,
            icon: n.get::<Option<String>>("icon").ok().flatten().unwrap_or_default(),
            overlay: n.get::<Option<Table>>("nodeOverlay").ok().flatten().and_then(|t| overlay(&t)),
        });
        raws.push(Raw { group, orbit, angle, connections });
    }

    let mut adjacency = vec![Vec::new(); nodes.len()];
    let mut edges = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (a, raw) in raws.iter().enumerate() {
        for &(other_id, conn_orbit) in &raw.connections {
            let Some(&b) = index.get(&other_id) else { continue };
            if a == b || !seen.insert((a.min(b), a.max(b))) {
                continue;
            }
            adjacency[a].push(b);
            adjacency[b].push(a);
            let shape = connector_shape(&nodes[a], &nodes[b], raw, &raws[b], conn_orbit, &radii);
            edges.push(Edge { a, b, shape });
        }
    }

    let bounds = nodes.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), n| (x0.min(n.x), y0.min(n.y), x1.max(n.x), y1.max(n.y)),
    );

    let mut sprites = HashMap::new();
    if let Some(sheets) = root.get::<Option<Table>>("spriteCoords").ok().flatten() {
        for pair in sheets.pairs::<String, Table>() {
            let (sheet, entries) = pair.map_err(lua_err("spriteCoords"))?;
            for entry in entries.pairs::<String, Table>() {
                let (name, r) = entry.map_err(lua_err("sprite"))?;
                let get = |k: &str| r.get::<f64>(k).map(|v| v as u32);
                if let (Ok(x), Ok(y), Ok(w), Ok(h)) = (get("x"), get("y"), get("w"), get("h")) {
                    sprites.insert(name, Sprite { sheet: sheet.clone(), x, y, w, h });
                }
            }
        }
    }

    let mut overlays = HashMap::new();
    if let Some(t) = root.get::<Option<Table>>("nodeOverlay").ok().flatten() {
        for (key, kinds) in [
            ("Normal", &[NodeKind::Normal, NodeKind::Attribute][..]),
            ("Notable", &[NodeKind::Notable][..]),
            ("Keystone", &[NodeKind::Keystone][..]),
            ("Socket", &[NodeKind::Socket][..]),
        ] {
            if let Some(o) = t.get::<Option<Table>>(key).ok().flatten().and_then(|t| overlay(&t)) {
                for &k in kinds {
                    overlays.insert(k, o.clone());
                }
            }
        }
    }

    let mut class_art = HashMap::new();
    if let Some(classes) = root.get::<Option<Table>>("classes").ok().flatten() {
        for class in classes.sequence_values::<Table>().filter_map(|c| c.ok()) {
            let Ok(name) = class.get::<String>("name") else { continue };
            let Some(bg) = class.get::<Option<Table>>("background").ok().flatten() else { continue };
            let num = |t: &Table, k: &str| t.get::<Option<f64>>(k).ok().flatten();
            let sub = |k: &str| bg.get::<Option<Table>>(k).ok().flatten().and_then(|t| num(&t, "width"));
            if let (Ok(image), Some(size)) = (bg.get::<String>("image"), num(&bg, "width")) {
                class_art.insert(name, ClassArt {
                    image,
                    x: num(&bg, "x").unwrap_or(0.0),
                    y: num(&bg, "y").unwrap_or(0.0),
                    size,
                    ring: sub("bg").unwrap_or(0.0),
                    active: sub("active").unwrap_or(0.0),
                    ascendancies: ascendancies(&class),
                });
            }
        }
    }

    return Ok(Tree {
        version: version.to_owned(),
        nodes,
        edges,
        adjacency,
        bounds,
        sprites,
        overlays,
        class_art,
    });

    fn ascendancies(class: &Table) -> Vec<Ascendancy> {
        let Some(list) = class.get::<Option<Table>>("ascendancies").ok().flatten() else {
            return Vec::new();
        };
        list.sequence_values::<Table>()
            .filter_map(|a| {
                let a = a.ok()?;
                let image = a.get::<Table>("background").ok()?.get::<String>("image").ok()?;
                Some(Ascendancy { name: a.get("name").ok()?, image })
            })
            .collect()
    }

    fn overlay(t: &Table) -> Option<Overlay> {
        Some(Overlay {
            alloc: t.get("alloc").ok()?,
            path: t.get("path").ok()?,
            unalloc: t.get("unalloc").ok()?,
        })
    }

    fn connector_shape(
        n1: &Node,
        n2: &Node,
        r1: &Raw,
        r2: &Raw,
        conn_orbit: i64,
        radii: &[f64],
    ) -> EdgeShape {
        let (dx, dy) = (n2.x - n1.x, n2.y - n1.y);
        let dist = (dx * dx + dy * dy).sqrt();
        if conn_orbit != 0 {
            if let Some(&r) = radii.get(conn_orbit.unsigned_abs() as usize)
                && dist > 0.0
                && dist < r * 2.0
            {
                let perp = (r * r - dist * dist / 4.0).sqrt() * conn_orbit.signum() as f64;
                let cx = n1.x + dx / 2.0 + perp * (dy / dist);
                let cy = n1.y + dy / 2.0 - perp * (dx / dist);
                return arc(n1, n2, cx, cy, r);
            }
            return EdgeShape::Line;
        }
        if r1.group == r2.group && r1.orbit == r2.orbit && r1.orbit > 0 {
            let r = radii.get(r1.orbit).copied().unwrap_or(0.0);
            // Centre of the group circle, recovered from node 1.
            let cx = n1.x - r1.angle.sin() * r;
            let cy = n1.y + r1.angle.cos() * r;
            return arc(n1, n2, cx, cy, r);
        }
        EdgeShape::Line
    }

    /// The shorter arc from n1 to n2 around (cx, cy).
    fn arc(n1: &Node, n2: &Node, cx: f64, cy: f64, r: f64) -> EdgeShape {
        let a1 = (n1.y - cy).atan2(n1.x - cx);
        let a2 = (n2.y - cy).atan2(n2.x - cx);
        let mut delta = a2 - a1;
        while delta > PI {
            delta -= 2.0 * PI;
        }
        while delta <= -PI {
            delta += 2.0 * PI;
        }
        EdgeShape::Arc { r, clockwise: delta > 0.0 }
    }
}

fn seq(t: &Table) -> Result<Vec<f64>> {
    t.sequence_values::<f64>()
        .collect::<mlua::Result<Vec<_>>>()
        .map_err(lua_err("number list"))
}

fn has(t: &Table, key: &str) -> bool {
    !matches!(t.get::<Value>(key), Ok(Value::Nil) | Err(_))
}

fn flag(t: &Table, key: &str) -> bool {
    t.get::<Option<bool>>(key).ok().flatten().unwrap_or(false)
}

impl Tree {
    /// Every class name with its start node index, in tree order.
    pub fn classes(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = self
            .nodes
            .iter()
            .enumerate()
            .flat_map(|(i, n)| n.classes.iter().map(move |c| (c.clone(), i)))
            // Classes without art (e.g. Templar, Marauder) aren't playable yet.
            .filter(|(c, _)| self.class_art.is_empty() || self.class_art.contains_key(c))
            .collect();
        out.sort();
        out
    }

    /// Shortest path (excluding already allocated nodes) from the allocated
    /// set to `target`, ending with `target`. Never passes through class starts.
    pub fn path_to(&self, allocated: &[bool], target: usize) -> Option<Vec<usize>> {
        if allocated[target] {
            return Some(Vec::new());
        }
        let mut prev = vec![usize::MAX; self.nodes.len()];
        let mut queue = VecDeque::new();
        for (i, &on) in allocated.iter().enumerate() {
            if on {
                prev[i] = i;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            if i == target {
                let mut path = Vec::new();
                let mut cur = target;
                while !allocated[cur] {
                    path.push(cur);
                    cur = prev[cur];
                }
                path.reverse();
                return Some(path);
            }
            for &next in &self.adjacency[i] {
                if prev[next] == usize::MAX && self.nodes[next].kind != NodeKind::ClassStart {
                    prev[next] = i;
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Removes `node`, then everything no longer connected to `start`.
    pub fn deallocate(&self, allocated: &mut [bool], start: usize, node: usize) {
        if node == start {
            return;
        }
        allocated[node] = false;
        let mut keep = vec![false; allocated.len()];
        keep[start] = true;
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            for &next in &self.adjacency[i] {
                if allocated[next] && !keep[next] {
                    keep[next] = true;
                    stack.push(next);
                }
            }
        }
        for (on, k) in allocated.iter_mut().zip(keep) {
            *on = *on && k;
        }
    }
}
