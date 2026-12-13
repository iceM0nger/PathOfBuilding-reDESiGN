//! The passive tree canvas: pan with drag, zoom with scroll or pinch, hover
//! for details and a path preview, click to allocate or remove nodes.
//!
//! The static tree (lines and unallocated nodes) is drawn from raster tiles
//! rendered on worker threads (see `tiles`); only the allocated path, the
//! hover preview and search rings are drawn live, as small GSK paths.

use super::art::{self, Pixels};
use super::data::{EdgeShape, NodeKind, Tree};
use super::tiles::{self, Scene, TileKey};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

const MIN_ZOOM: f64 = 0.02;
const MAX_ZOOM: f64 = 1.5;
/// Pointer travel (px) below which a drag counts as a click.
const CLICK_SLOP: f64 = 5.0;
/// Tiles kept in memory (each 1 MiB) and rendered at once.
const TILE_CACHE: usize = 160;
const TILE_JOBS: usize = 6;

#[derive(Clone, Copy)]
enum Frame {
    Path,
    Allocated,
}

fn rgba(hex: u32, alpha: f32) -> gdk::RGBA {
    gdk::RGBA::new(
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        alpha,
    )
}

#[derive(Clone)]
struct Palette {
    background: gdk::RGBA,
    edge_allocated: gdk::RGBA,
    edge_preview: gdk::RGBA,
    node_allocated: gdk::RGBA,
    node_preview: gdk::RGBA,
    search: gdk::RGBA,
    hover: gdk::RGBA,
}

impl Palette {
    fn new() -> Self {
        Self {
            background: rgba(0x0c0f16, 1.0),
            edge_allocated: rgba(0xe8c170, 1.0),
            edge_preview: rgba(0x7fd1ff, 0.9),
            node_allocated: rgba(0xe8c170, 1.0),
            node_preview: rgba(0x7fd1ff, 1.0),
            search: rgba(0x5ef0c0, 1.0),
            hover: rgba(0xffffff, 1.0),
        }
    }
}

pub struct State {
    pub tree: Rc<Tree>,
    allocated: Vec<bool>,
    start: usize,
    zoom: f64,
    cx: f64,
    cy: f64,
    fitted: bool,
    hover: Option<usize>,
    preview: Vec<usize>,
    matches: Vec<bool>,
    drag_origin: (f64, f64),
    /// Last pointer position in widget coordinates (zoom anchor).
    pointer: (f64, f64),
    palette: Palette,
    /// Set while a drag pans the view (hover is paused).
    dragging: bool,
    scene: Arc<Scene>,
    /// Rendered tiles (None = empty tile) with the frame they were last drawn in.
    tiles: HashMap<TileKey, (Option<gdk::Texture>, u64)>,
    pending: HashSet<TileKey>,
    frame: u64,
    allocated_edges: Option<gsk::Path>,
    allocated_nodes: Option<gsk::Path>,
    preview_edges: Option<gsk::Path>,
    preview_nodes: Option<gsk::Path>,
    match_rings: Option<gsk::Path>,
    on_change: Option<Box<dyn Fn(usize)>>,
    class_name: String,
    /// Debug benchmark: layers to skip (1 tiles, 2 overlays, 4 class art, 8 background tile).
    skip: u8,
    /// Chosen ascendancy of the current class, if any.
    ascendancy: Option<String>,
    textures: HashMap<String, Vec<gdk::Texture>>,
    /// Device pixels per tree unit used to pick texture sizes (the tile level's zoom).
    art_zoom: f64,
    art_level: u8,
    background_layer: Option<gsk::RenderNode>,
    allocated_layer: Option<gsk::RenderNode>,
    preview_layer: Option<gsk::RenderNode>,
}

type StartHandler = Rc<dyn Fn(usize, f64, f64)>;

fn point(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

fn edge_path(tree: &Tree, keep: impl Fn(usize, usize) -> bool) -> Option<gsk::Path> {
    let builder = gsk::PathBuilder::new();
    let mut any = false;
    for e in &tree.edges {
        if !keep(e.a, e.b) {
            continue;
        }
        any = true;
        let (a, b) = (&tree.nodes[e.a], &tree.nodes[e.b]);
        builder.move_to(a.x as f32, a.y as f32);
        match e.shape {
            EdgeShape::Line => builder.line_to(b.x as f32, b.y as f32),
            EdgeShape::Arc { r, clockwise } => builder.svg_arc_to(
                r as f32, r as f32, 0.0, false, clockwise, b.x as f32, b.y as f32,
            ),
        }
    }
    any.then(|| builder.to_path())
}

fn node_path(tree: &Tree, scale: f64, keep: impl Fn(usize) -> bool) -> Option<gsk::Path> {
    let builder = gsk::PathBuilder::new();
    let mut any = false;
    for (i, n) in tree.nodes.iter().enumerate() {
        if keep(i) {
            any = true;
            builder.add_circle(&point(n.x, n.y), (n.kind.radius() * scale) as f32);
        }
    }
    any.then(|| builder.to_path())
}

impl State {
    fn new(tree: Rc<Tree>, start: usize, class_name: String) -> Self {
        let scene = Arc::new(Scene::new(&tree, &[], 0));
        let mut allocated = vec![false; tree.nodes.len()];
        allocated[start] = true;
        let matches = vec![false; tree.nodes.len()];
        let mut state = Self {
            tree,
            allocated,
            start,
            zoom: 0.05,
            cx: 0.0,
            cy: 0.0,
            fitted: false,
            hover: None,
            preview: Vec::new(),
            matches,
            drag_origin: (0.0, 0.0),
            pointer: (0.0, 0.0),
            palette: Palette::new(),
            dragging: false,
            scene,
            tiles: HashMap::new(),
            pending: HashSet::new(),
            frame: 0,
            allocated_edges: None,
            allocated_nodes: None,
            preview_edges: None,
            preview_nodes: None,
            match_rings: None,
            on_change: None,
            class_name,
            skip: 0,
            ascendancy: None,
            textures: HashMap::new(),
            art_zoom: tiles::level_zoom(0),
            art_level: 0,
            background_layer: None,
            allocated_layer: None,
            preview_layer: None,
        };
        state.rebuild_allocated();
        state
    }

    pub fn points(&self) -> usize {
        self.allocated.iter().filter(|&&a| a).count().saturating_sub(1)
    }

    fn rebuild_allocated(&mut self) {
        let tree = self.tree.clone();
        let alloc = &self.allocated;
        self.allocated_edges = edge_path(&tree, |a, b| alloc[a] && alloc[b]);
        self.allocated_nodes = node_path(&tree, 0.62, |i| alloc[i]);
        let on: Vec<usize> = (0..alloc.len()).filter(|&i| alloc[i]).collect();
        self.allocated_layer = self.art_layer(&on, Frame::Allocated);
        if let Some(cb) = &self.on_change {
            cb(self.points());
        }
    }

    fn set_hover(&mut self, hover: Option<usize>) -> bool {
        if hover == self.hover {
            return false;
        }
        self.hover = hover;
        self.preview = match hover {
            Some(i) if !self.allocated[i] => self.tree.path_to(&self.allocated, i).unwrap_or_default(),
            _ => Vec::new(),
        };
        let tree = self.tree.clone();
        let mut on_path = self.allocated.clone();
        for &i in &self.preview {
            on_path[i] = true;
        }
        let in_preview = |i: usize| self.preview.contains(&i);
        self.preview_edges = edge_path(&tree, |a, b| {
            on_path[a] && on_path[b] && (in_preview(a) || in_preview(b))
        });
        self.preview_nodes = node_path(&tree, 0.62, in_preview);
        self.preview_layer = self.art_layer(&self.preview, Frame::Path);
        true
    }

    fn frame_name(&self, i: usize, frame: Frame) -> Option<&str> {
        let node = &self.tree.nodes[i];
        let o = node.overlay.as_ref().or_else(|| self.tree.overlays.get(&node.kind))?;
        Some(match frame {
            Frame::Path => &o.path,
            Frame::Allocated => &o.alloc,
        })
    }

    fn draw_sprite(&self, snapshot: &gtk::Snapshot, name: &str, x: f64, y: f64, size: f64) {
        // `size` is a half-width, as in upstream's DrawAsset.
        // Plain texture nodes: GTK 4.14 renders scaled-texture nodes slowly.
        if let Some(texture) = self.textures.get(name).and_then(|c| art::pick(c, size * 2.0 * self.art_zoom)) {
            let full = (size * 2.0) as f32;
            snapshot.append_texture(texture, &graphene::Rect::new((x - size) as f32, (y - size) as f32, full, full));
        }
    }

    /// Full-brightness icons with the given frame, for nodes drawn over the base layer.
    fn art_layer(&self, nodes: &[usize], frame: Frame) -> Option<gsk::RenderNode> {
        if self.textures.is_empty() || nodes.is_empty() {
            return None;
        }
        let snapshot = gtk::Snapshot::new();
        for &i in nodes {
            let n = &self.tree.nodes[i];
            if n.kind == NodeKind::ClassStart {
                continue;
            }
            let (icon, frame_size) = n.kind.art_size();
            self.draw_sprite(&snapshot, &n.icon, n.x, n.y, icon);
            if let Some(f) = self.frame_name(i, frame) {
                self.draw_sprite(&snapshot, f, n.x, n.y, frame_size);
            }
        }
        snapshot.to_node()
    }

    /// Class portrait in the centre, the ring around it, and the highlight
    /// that points at the class's start node.
    fn rebuild_background(&mut self) {
        let Some(art) = self.tree.class_art.get(&self.class_name) else {
            self.background_layer = None;
            return;
        };
        let snapshot = gtk::Snapshot::new();
        self.draw_sprite(&snapshot, self.portrait().unwrap_or(&art.image), art.x, art.y, art.size);
        if art.active > 0.0
            && let Some(texture) =
                self.textures.get("BGTreeActive").and_then(|c| art::pick(c, art.active * 2.0 * self.art_zoom))
        {
            let start = &self.tree.nodes[self.start];
            let angle = std::f64::consts::FRAC_PI_2 + (start.y - art.y).atan2(start.x - art.x);
            let half = art.active;
            snapshot.save();
            snapshot.translate(&point(art.x, art.y));
            snapshot.rotate(angle.to_degrees() as f32);
            snapshot.append_texture(
                texture,
                &graphene::Rect::new(-half as f32, -half as f32, (half * 2.0) as f32, (half * 2.0) as f32),
            );
            snapshot.restore();
        }
        if art.ring > 0.0 {
            self.draw_sprite(&snapshot, "BGTree", art.x, art.y, art.ring);
        }
        self.background_layer = snapshot.to_node();
    }

    /// Sprite name of the centre portrait: the ascendancy's when one is chosen.
    fn portrait(&self) -> Option<&str> {
        let art = self.tree.class_art.get(&self.class_name)?;
        let chosen = self.ascendancy.as_deref().and_then(|name| {
            art.ascendancies.iter().find(|a| a.name == name).map(|a| a.image.as_str())
        });
        Some(chosen.unwrap_or(&art.image))
    }

    fn rebuild_art(&mut self) {
        self.rebuild_background();
        let on: Vec<usize> = (0..self.allocated.len()).filter(|&i| self.allocated[i]).collect();
        self.allocated_layer = self.art_layer(&on, Frame::Allocated);
        self.preview_layer = self.art_layer(&self.preview, Frame::Path);
    }

    /// Whether nodes are drawn as art (true) or dots at this zoom.
    fn art_mode(&self, level: u8) -> bool {
        tiles::level_zoom(level) >= tiles::ART_ZOOM && !self.textures.is_empty()
    }

    fn draw_tile(snapshot: &gtk::Snapshot, texture: &gdk::Texture, key: TileKey) {
        let span = tiles::tile_span(key.level);
        snapshot.append_texture(
            texture,
            &graphene::Rect::new(
                (f64::from(key.x) * span) as f32,
                (f64::from(key.y) * span) as f32,
                span as f32,
                span as f32,
            ),
        );
    }

    /// Stand-in for a tile still rendering: a coarser cached tile clipped to
    /// its area, or the finer tiles under it.
    fn draw_fallback(&self, snapshot: &gtk::Snapshot, key: TileKey) {
        let span = tiles::tile_span(key.level);
        let rect = graphene::Rect::new(
            (f64::from(key.x) * span) as f32,
            (f64::from(key.y) * span) as f32,
            span as f32,
            span as f32,
        );
        for up in 1..=key.level.min(3) {
            let f = 1 << up;
            let parent = TileKey { level: key.level - up, x: key.x.div_euclid(f), y: key.y.div_euclid(f) };
            if let Some((cached, _)) = self.tiles.get(&parent) {
                if let Some(texture) = cached {
                    snapshot.push_clip(&rect);
                    Self::draw_tile(snapshot, texture, parent);
                    snapshot.pop();
                }
                return;
            }
        }
        if key.level < tiles::MAX_LEVEL {
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let child = TileKey { level: key.level + 1, x: key.x * 2 + dx, y: key.y * 2 + dy };
                if let Some((Some(texture), _)) = self.tiles.get(&child) {
                    Self::draw_tile(snapshot, texture, child);
                }
            }
        }
    }

    /// Starts rendering missing tiles on worker threads, a few at a time.
    fn request_tiles(&mut self, keys: &[TileKey], view: &super::view::TreeView) {
        for &key in keys {
            if self.pending.len() >= TILE_JOBS {
                break;
            }
            if self.pending.contains(&key) || self.tiles.contains_key(&key) {
                continue;
            }
            self.pending.insert(key);
            let scene = self.scene.clone();
            let weak = view.downgrade();
            glib::spawn_future_local(async move {
                let generation = scene.generation;
                let result = gio::spawn_blocking(move || tiles::render(&scene, key)).await;
                if let (Ok(pixels), Some(view)) = (result, weak.upgrade()) {
                    view.tile_ready(generation, key, pixels);
                }
            });
        }
    }

    fn evict_tiles(&mut self) {
        if self.tiles.len() <= TILE_CACHE {
            return;
        }
        let mut by_age: Vec<(u64, TileKey)> = self.tiles.iter().map(|(k, v)| (v.1, *k)).collect();
        by_age.sort_unstable_by_key(|e| e.0);
        for (_, key) in by_age.into_iter().take(self.tiles.len() - TILE_CACHE * 3 / 4) {
            self.tiles.remove(&key);
        }
    }

    fn screen_to_tree(&self, w: f64, h: f64, x: f64, y: f64) -> (f64, f64) {
        (self.cx + (x - w / 2.0) / self.zoom, self.cy + (y - h / 2.0) / self.zoom)
    }

    fn hit(&self, w: f64, h: f64, x: f64, y: f64) -> Option<usize> {
        let (tx, ty) = self.screen_to_tree(w, h, x, y);
        let min_reach = 7.0 / self.zoom;
        self.tree
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (i, (n.x - tx).hypot(n.y - ty), n.kind.radius().max(min_reach)))
            .filter(|&(_, d, reach)| d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _, _)| i)
    }

    fn fit(&mut self, w: f64, h: f64) {
        let (x0, y0, x1, y1) = self.tree.bounds;
        let margin = 600.0;
        self.zoom = (w / (x1 - x0 + margin)).min(h / (y1 - y0 + margin)).clamp(MIN_ZOOM, MAX_ZOOM);
        self.cx = (x0 + x1) / 2.0;
        self.cy = (y0 + y1) / 2.0;
    }

    fn zoom_at(&mut self, w: f64, h: f64, x: f64, y: f64, zoom: f64) {
        let (tx, ty) = self.screen_to_tree(w, h, x, y);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.cx = tx - (x - w / 2.0) / self.zoom;
        self.cy = ty - (y - h / 2.0) / self.zoom;
    }

    fn click(&mut self, node: usize) {
        if self.allocated[node] {
            let tree = self.tree.clone();
            tree.deallocate(&mut self.allocated, self.start, node);
        } else if let Some(path) = self.tree.path_to(&self.allocated, node) {
            for i in path {
                self.allocated[i] = true;
            }
        }
        self.hover = None;
        self.set_hover(Some(node));
        self.rebuild_allocated();
    }

    fn tooltip_markup(&self, i: usize) -> String {
        let node = &self.tree.nodes[i];
        let esc = |s: &str| glib::markup_escape_text(s).to_string();
        let mut out = format!(
            "<b>{}</b>\n<span size=\"small\" alpha=\"70%\">{}</span>",
            esc(&node.name),
            node.kind.label()
        );
        if !node.stats.is_empty() {
            out.push('\n');
            for s in &node.stats {
                out.push_str(&format!("\n<span foreground=\"#9ab8ff\">{}</span>", esc(s)));
            }
        }
        if let Some(f) = &node.flavour {
            out.push_str(&format!("\n\n<i><span alpha=\"70%\">{}</span></i>", esc(f)));
        }
        let hint = if node.kind == NodeKind::ClassStart {
            "Click to choose a class".to_owned()
        } else if self.allocated[i] {
            "Click to remove (and nodes that depend on it)".to_owned()
        } else {
            match self.tree.path_to(&self.allocated, i) {
                Some(p) if p.len() == 1 => "Click to allocate · 1 point".to_owned(),
                Some(p) => format!("Click to allocate · {} points", p.len()),
                None => "Not reachable from your class".to_owned(),
            }
        };
        out.push_str(&format!("\n\n<span size=\"small\" alpha=\"70%\">{hint}</span>"));
        out
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct TreeView {
        pub state: RefCell<Option<State>>,
        /// Called with (start node, x, y in widget coordinates) when a class start is clicked.
        pub on_start_clicked: RefCell<Option<StartHandler>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TreeView {
        const NAME: &'static str = "PobTreeView";
        type Type = super::TreeView;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for TreeView {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for TreeView {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            // Popovers attached to the canvas (the class menu) follow it.
            let mut child = self.obj().first_child();
            while let Some(widget) = child {
                if let Some(popover) = widget.downcast_ref::<gtk::Popover>() {
                    popover.present();
                }
                child = widget.next_sibling();
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (w, h) = (widget.width() as f64, widget.height() as f64);
            let mut guard = self.state.borrow_mut();
            let Some(s) = guard.as_mut() else { return };
            if !s.fitted && w > 0.0 {
                s.fit(w, h);
                s.fitted = true;
            }
            let palette = s.palette.clone();
            let p = &palette;
            let full = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
            snapshot.append_color(&p.background, &full);
            if let Some(tile) = s.textures.get("Background2").and_then(|c| c.first()).filter(|_| s.skip & 8 == 0) {
                let size = graphene::Rect::new(0.0, 0.0, tile.width() as f32, tile.height() as f32);
                snapshot.push_repeat(&full, Some(&size));
                snapshot.append_texture(tile, &size);
                snapshot.pop();
            }

            snapshot.save();
            snapshot.translate(&graphene::Point::new((w / 2.0) as f32, (h / 2.0) as f32));
            snapshot.scale(s.zoom as f32, s.zoom as f32);
            snapshot.translate(&point(-s.cx, -s.cy));

            // One screen pixel in tree units, to keep lines visible when zoomed out.
            let px = 1.0 / s.zoom;
            let stroke = |width: f64| {
                let st = gsk::Stroke::new(width as f32);
                st.set_line_cap(gsk::LineCap::Round);
                st
            };

            if let Some(layer) = s.background_layer.as_ref().filter(|_| s.skip & 4 == 0) {
                snapshot.append_node(layer);
            }
            // Static tree from tiles at the sharpest needed level.
            let scale = widget.native().and_then(|n| n.surface()).map_or(1.0, |s| s.scale());
            let level = tiles::level_for(s.zoom * scale);
            if level != s.art_level {
                // Pick texture sizes for the new zoom band.
                s.art_level = level;
                s.art_zoom = tiles::level_zoom(level);
                s.rebuild_art();
            }
            let art_mode = s.art_mode(level);
            if s.skip & 1 == 0 {
                s.frame += 1;
                let span = tiles::tile_span(level);
                let (x0, y0) = s.screen_to_tree(w, h, 0.0, 0.0);
                let (x1, y1) = s.screen_to_tree(w, h, w, h);
                let range = |a: f64, b: f64| ((a / span).floor() as i32, (b / span).floor() as i32);
                let ((tx0, tx1), (ty0, ty1)) = (range(x0, x1), range(y0, y1));
                let mut missing = Vec::new();
                for ty in ty0..=ty1 {
                    for tx in tx0..=tx1 {
                        let key = TileKey { level, x: tx, y: ty };
                        let frame = s.frame;
                        match s.tiles.get_mut(&key) {
                            Some(entry) => {
                                entry.1 = frame;
                                if let Some(texture) = &entry.0 {
                                    State::draw_tile(snapshot, texture, key);
                                }
                            }
                            None => {
                                s.draw_fallback(snapshot, key);
                                missing.push(key);
                            }
                        }
                    }
                }
                // Then the ring around the view, so short pans are ready.
                for ty in ty0 - 1..=ty1 + 1 {
                    for tx in tx0 - 1..=tx1 + 1 {
                        if tx < tx0 || tx > tx1 || ty < ty0 || ty > ty1 {
                            missing.push(TileKey { level, x: tx, y: ty });
                        }
                    }
                }
                s.request_tiles(&missing, &widget);
                s.evict_tiles();
            }
            if let Some(path) = s.allocated_edges.as_ref().filter(|_| s.skip & 2 == 0) {
                snapshot.append_stroke(path, &stroke((12.0f64).max(2.4 * px)), &p.edge_allocated);
            }
            if let Some(path) = &s.preview_edges {
                snapshot.append_stroke(path, &stroke((10.0f64).max(2.0 * px)), &p.edge_preview);
            }

            if s.skip & 2 != 0 {
            } else if art_mode {
                for layer in [&s.allocated_layer, &s.preview_layer].into_iter().flatten() {
                    snapshot.append_node(layer);
                }
            } else {
                if let Some(path) = &s.allocated_nodes {
                    snapshot.append_fill(path, gsk::FillRule::Winding, &p.node_allocated);
                }
                if let Some(path) = &s.preview_nodes {
                    snapshot.append_fill(path, gsk::FillRule::Winding, &p.node_preview);
                }
            }
            if let Some(path) = &s.match_rings {
                snapshot.append_stroke(path, &stroke((8.0f64).max(2.0 * px)), &p.search);
            }
            if let Some(i) = s.hover {
                let n = &s.tree.nodes[i];
                let b = gsk::PathBuilder::new();
                b.add_circle(&point(n.x, n.y), (n.kind.radius() + (6.0f64).max(3.0 * px)) as f32);
                snapshot.append_stroke(&b.to_path(), &stroke((4.0f64).max(1.5 * px)), &p.hover);
            }
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct TreeView(ObjectSubclass<imp::TreeView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl TreeView {
    pub fn new(tree: Rc<Tree>, start: usize, class_name: &str) -> Self {
        let view: Self = glib::Object::builder().build();
        view.set_hexpand(true);
        view.set_vexpand(true);
        view.set_focusable(true);
        view.set_has_tooltip(true);
        view.set_overflow(gtk::Overflow::Hidden);
        view.set_cursor_from_name(Some("grab"));
        view.update_property(&[gtk::accessible::Property::Label("Passive skill tree")]);
        *view.imp().state.borrow_mut() = Some(State::new(tree, start, class_name.to_owned()));
        view.add_controllers();
        view
    }

    fn with_state<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(self.imp().state.borrow_mut().as_mut().expect("tree state"))
    }

    fn size(&self) -> (f64, f64) {
        (self.width() as f64, self.height() as f64)
    }

    /// Debug: measure real frame times while zooming and panning, with layers
    /// on and off, using the window's frame clock.
    #[cfg(debug_assertions)]
    pub fn debug_bench(&self) {
        let configs: Vec<(f64, u8, &str)> = [0.04, 0.12, 0.3]
            .into_iter()
            .flat_map(|z| {
                [(0u8, "all"), (1, "no tiles"), (2, "no overlays"), (4, "no class art"), (15, "nothing")]
                    .into_iter()
                    .map(move |(k, l)| (z, k, l))
            })
            .collect();
        let step = Rc::new(std::cell::Cell::new((0usize, 0u32, 0i64)));
        const FRAMES: u32 = 40;
        self.add_tick_callback(move |view, clock| {
            let (config, frame, started) = step.get();
            let Some(&(zoom, skip, label)) = configs.get(config) else {
                view.with_state(|s| s.skip = 0);
                println!("bench done");
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time();
            if frame == 0 {
                step.set((config, 1, now));
            } else if frame > FRAMES {
                let ms = (now - started) as f64 / 1000.0 / FRAMES as f64;
                let scale = view.native().and_then(|n| n.surface()).map_or(1.0, |s| s.scale());
                let (tiles, pending) = view.with_state(|s| (s.tiles.len(), s.pending.len()));
                println!("bench zoom {zoom:<5} {label:<13} {ms:6.1} ms/frame  (scale {scale}, level {}, {tiles} tiles, {pending} pending)", tiles::level_for(zoom * scale));
                step.set((config + 1, 0, 0));
                return glib::ControlFlow::Continue;
            } else {
                step.set((config, frame + 1, started));
            }
            view.with_state(|s| {
                s.skip = skip;
                s.zoom = zoom * (1.0 + 0.004 * frame as f64);
                (s.cx, s.cy) = (frame as f64 * 8.0 / zoom, -1500.0);
            });
            view.queue_draw();
            glib::ControlFlow::Continue
        });
    }

    /// Debug: act as if the start point of `class` was clicked.
    #[cfg(debug_assertions)]
    pub fn debug_click_start(&self, class: &str) {
        let node = self.with_state(|s| {
            s.tree.nodes.iter().position(|n| n.classes.iter().any(|c| c == class))
        });
        let handler = self.imp().on_start_clicked.borrow().clone();
        if let (Some(node), Some(handler)) = (node, handler) {
            let (x, y) = self.node_position(node);
            handler(node, x, y);
        }
    }

    pub fn connect_start_clicked(&self, f: impl Fn(usize, f64, f64) + 'static) {
        *self.imp().on_start_clicked.borrow_mut() = Some(Rc::new(f));
    }

    /// Widget position of a node, for pointing popovers at it.
    pub fn node_position(&self, node: usize) -> (f64, f64) {
        let (w, h) = self.size();
        self.with_state(|s| {
            let n = &s.tree.nodes[node];
            ((n.x - s.cx) * s.zoom + w / 2.0, (n.y - s.cy) * s.zoom + h / 2.0)
        })
    }

    pub fn connect_points_changed(&self, f: impl Fn(usize) + 'static) {
        self.with_state(|s| {
            f(s.points());
            s.on_change = Some(Box::new(f));
        });
    }

    pub fn tree(&self) -> Rc<Tree> {
        self.with_state(|s| s.tree.clone())
    }

    /// Adds decoded artwork and redraws with it. Node sprites also go into
    /// the tile scene, which then re-renders.
    pub fn add_art(&self, pixels: Vec<Pixels>) {
        self.with_state(|s| {
            s.textures.extend(art::textures(&pixels));
            let node_sprites: HashSet<String> = art::base_sprites(&s.tree).into_iter().collect();
            if pixels.iter().any(|p| node_sprites.contains(&p.name)) {
                let generation = s.scene.generation + 1;
                s.scene = Arc::new(Scene::new(&s.tree, &pixels, generation));
                s.tiles.clear();
                s.pending.clear();
            }
            s.rebuild_art();
        });
        self.queue_draw();
    }

    fn tile_ready(&self, generation: u64, key: TileKey, pixels: Option<tiles::TilePixels>) {
        self.with_state(|s| {
            if generation != s.scene.generation {
                return;
            }
            s.pending.remove(&key);
            let texture = pixels.map(|p| {
                gdk::MemoryTexture::new(
                    tiles::TILE,
                    tiles::TILE,
                    gdk::MemoryFormat::B8g8r8a8Premultiplied,
                    &glib::Bytes::from_owned(p.data),
                    p.stride,
                )
                .upcast::<gdk::Texture>()
            });
            let frame = s.frame;
            s.tiles.insert(key, (texture, frame));
        });
        self.queue_draw();
    }

    pub fn class_name(&self) -> String {
        self.with_state(|s| s.class_name.clone())
    }

    /// The current class's portrait sprite, if it isn't loaded yet.
    pub fn missing_class_sprite(&self) -> Option<String> {
        self.with_state(|s| {
            let image = s.portrait()?;
            (!s.textures.contains_key(image)).then(|| image.to_owned())
        })
    }

    pub fn ascendancy(&self) -> Option<String> {
        self.with_state(|s| s.ascendancy.clone())
    }

    /// Picks an ascendancy of the current class (None for the base class).
    pub fn set_ascendancy(&self, name: Option<&str>) {
        self.with_state(|s| {
            s.ascendancy = name.map(str::to_owned);
            s.rebuild_background();
        });
        self.queue_draw();
    }

    /// (zoom, centre x, centre y) in tree units.
    pub fn view_state(&self) -> (f64, f64, f64) {
        self.with_state(|s| (s.zoom, s.cx, s.cy))
    }

    pub fn set_view(&self, zoom: f64, cx: f64, cy: f64) {
        self.with_state(|s| {
            s.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            (s.cx, s.cy) = (cx, cy);
            s.fitted = true;
        });
        self.queue_draw();
    }

    /// Switch class: clears the allocation and centres on the new start.
    pub fn set_class_start(&self, start: usize, class_name: &str) {
        self.with_state(|s| {
            if s.class_name != class_name {
                s.ascendancy = None;
            }
            s.class_name = class_name.to_owned();
            s.start = start;
            s.allocated.iter_mut().for_each(|a| *a = false);
            s.allocated[start] = true;
            let n = &s.tree.nodes[start];
            (s.cx, s.cy, s.zoom) = (n.x, n.y, s.zoom.max(0.12));
            s.hover = None;
            s.set_hover(None);
            s.rebuild_allocated();
            s.rebuild_background();
        });
        self.queue_draw();
    }

    pub fn reset(&self) {
        let (start, name) = self.with_state(|s| (s.start, s.class_name.clone()));
        self.set_class_start(start, &name);
    }

    pub fn fit(&self) {
        let (w, h) = self.size();
        self.with_state(|s| s.fit(w, h));
        self.queue_draw();
    }

    pub fn zoom_by(&self, factor: f64) {
        let (w, h) = self.size();
        self.with_state(|s| s.zoom_at(w, h, w / 2.0, h / 2.0, s.zoom * factor));
        self.queue_draw();
    }

    /// Highlights nodes whose name or stats contain `query`; returns the count.
    pub fn search(&self, query: &str) -> usize {
        let q = query.trim().to_lowercase();
        let count = self.with_state(|s| {
            let tree = s.tree.clone();
            for (m, n) in s.matches.iter_mut().zip(&tree.nodes) {
                *m = q.chars().count() >= 2
                    && (n.name.to_lowercase().contains(&q)
                        || n.stats.iter().any(|st| st.to_lowercase().contains(&q)));
            }
            let matches = &s.matches;
            s.match_rings = node_path(&tree, 1.35, |i| matches[i]);
            matches.iter().filter(|&&m| m).count()
        });
        self.queue_draw();
        count
    }

    /// Debug builds: scripted view state for snapshots, e.g.
    /// `POB_DEBUG_TREE="zoom=0.3;alloc=Notable A,Notable B;hover=Name;search=fire"`.
    /// `alloc` and `hover` pick the closest reachable node with that name.
    #[cfg(debug_assertions)]
    pub fn debug_script(&self, spec: &str) {
        for cmd in spec.split(';') {
            let Some((key, value)) = cmd.split_once('=') else { continue };
            match key.trim() {
                "search" => {
                    self.search(value);
                }
                key => self.with_state(|s| {
                    let nearest = |s: &State, name: &str| {
                        (0..s.tree.nodes.len())
                            .filter(|&i| s.tree.nodes[i].name.eq_ignore_ascii_case(name.trim()))
                            .filter_map(|i| s.tree.path_to(&s.allocated, i).map(|p| (p.len(), i)))
                            .min()
                            .map(|(_, i)| i)
                    };
                    match key {
                        "zoom" => {
                            let start = &s.tree.nodes[s.start];
                            (s.cx, s.cy) = (start.x, start.y - 600.0);
                            s.zoom = value.parse().unwrap_or(0.2);
                            s.fitted = true;
                        }
                        "alloc" => {
                            for name in value.split(',') {
                                match nearest(s, name) {
                                    Some(i) => s.click(i),
                                    None => eprintln!("debug: no reachable node named {name:?}"),
                                }
                            }
                            s.set_hover(None);
                        }
                        "hover" => {
                            let hit = nearest(s, value);
                            s.set_hover(hit);
                        }
                        other => eprintln!("debug: unknown tree command {other:?}"),
                    }
                }),
            }
        }
        self.queue_draw();
    }

    fn add_controllers(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = view)] self,
            move |_, x, y| {
                let (w, h) = view.size();
                if view.with_state(|s| {
                    s.pointer = (x, y);
                    if s.dragging {
                        return false;
                    }
                    let hit = s.hit(w, h, x, y);
                    s.set_hover(hit)
                }) {
                    view.queue_draw();
                }
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = view)] self,
            move |_| {
                if view.with_state(|s| s.set_hover(None)) {
                    view.queue_draw();
                }
            }
        ));
        self.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        scroll.connect_scroll(glib::clone!(
            #[weak(rename_to = view)] self,
            #[upgrade_or] glib::Propagation::Proceed,
            move |_, _, dy| {
                let (w, h) = view.size();
                view.with_state(|s| {
                    let (x, y) = s.pointer;
                    s.zoom_at(w, h, x, y, s.zoom * 1.18f64.powf(-dy))
                });
                view.queue_draw();
                glib::Propagation::Stop
            }
        ));
        self.add_controller(scroll);

        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = view)] self,
            move |_, _, _| {
                view.grab_focus();
                view.with_state(|s| s.drag_origin = (s.cx, s.cy));
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = view)] self,
            move |_, dx, dy| {
                if dx.hypot(dy) < CLICK_SLOP {
                    return;
                }
                view.set_cursor_from_name(Some("grabbing"));
                view.with_state(|s| {
                    if !s.dragging {
                        s.dragging = true;
                        s.set_hover(None);
                    }
                    s.cx = s.drag_origin.0 - dx / s.zoom;
                    s.cy = s.drag_origin.1 - dy / s.zoom;
                });
                view.queue_draw();
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = view)] self,
            move |gesture, dx, dy| {
                view.set_cursor_from_name(Some("grab"));
                view.with_state(|s| s.dragging = false);
                if dx.hypot(dy) >= CLICK_SLOP {
                    return;
                }
                let Some((x, y)) = gesture.start_point() else { return };
                let (w, h) = view.size();
                let Some(node) = view.with_state(|s| s.hit(w, h, x, y)) else { return };
                if view.with_state(|s| s.tree.nodes[node].kind == NodeKind::ClassStart) {
                    // Outside the state borrow: the handler changes the class.
                    let handler = view.imp().on_start_clicked.borrow().clone();
                    if let Some(handler) = handler {
                        handler(node, x, y);
                    }
                    return;
                }
                view.with_state(|s| s.click(node));
                view.queue_draw();
            }
        ));
        self.add_controller(drag);

        let pinch = gtk::GestureZoom::new();
        let pinch_start = Rc::new(std::cell::Cell::new(1.0));
        pinch.connect_begin(glib::clone!(
            #[weak(rename_to = view)] self,
            #[strong] pinch_start,
            move |_, _| pinch_start.set(view.with_state(|s| s.zoom))
        ));
        pinch.connect_scale_changed(glib::clone!(
            #[weak(rename_to = view)] self,
            #[strong] pinch_start,
            move |gesture, scale| {
                let (w, h) = view.size();
                let (x, y) = gesture.bounding_box_center().unwrap_or((w / 2.0, h / 2.0));
                view.with_state(|s| s.zoom_at(w, h, x, y, pinch_start.get() * scale));
                view.queue_draw();
            }
        ));
        self.add_controller(pinch);

        self.connect_query_tooltip(|view, x, y, _, tooltip| {
            let (w, h) = view.size();
            view.with_state(|s| match s.hit(w, h, x as f64, y as f64) {
                Some(i) => {
                    tooltip.set_markup(Some(&s.tooltip_markup(i)));
                    true
                }
                None => false,
            })
        });
    }
}
