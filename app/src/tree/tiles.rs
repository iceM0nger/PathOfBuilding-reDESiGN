//! Raster tiles for the static part of the tree: every connection line plus
//! the unallocated nodes (dots when zoomed out, dimmed art when zoomed in).
//!
//! GTK rasterises path strokes on the CPU each frame, which made panning and
//! zooming slow with thousands of lines. Instead the tree is cut into square
//! tiles per zoom level, like a map, rendered with cairo on worker threads and
//! drawn as plain textures. Only allocated/preview overlays stay live.

use super::art::Pixels;
use super::data::{EdgeShape, NodeKind, Tree};
use gtk::cairo;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// Tile edge in pixels.
pub const TILE: i32 = 512;
/// Zoom of level 0; each level doubles it.
const BASE_ZOOM: f64 = 1.0 / 32.0;
pub const MAX_LEVEL: u8 = 6;
/// Below this tile zoom, nodes are drawn as dots instead of art.
pub const ART_ZOOM: f64 = 0.07;
/// Spatial index cell, in tree units.
const CELL: f64 = 1024.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub level: u8,
    pub x: i32,
    pub y: i32,
}

pub fn level_zoom(level: u8) -> f64 {
    BASE_ZOOM * f64::from(1u32 << level)
}

/// The coarsest level that is still at least as sharp as `zoom` device pixels per unit.
pub fn level_for(zoom: f64) -> u8 {
    (0..=MAX_LEVEL).find(|&l| level_zoom(l) >= zoom).unwrap_or(MAX_LEVEL)
}

/// Tree-space edge length of one tile at `level`.
pub fn tile_span(level: u8) -> f64 {
    f64::from(TILE) / level_zoom(level)
}

/// Premultiplied BGRA pixels, cairo's ARGB32 layout on little-endian machines.
struct Image {
    width: i32,
    height: i32,
    data: Vec<u8>,
}

struct SceneNode {
    x: f64,
    y: f64,
    kind: NodeKind,
    icon: Option<usize>,
    frame: Option<usize>,
}

enum Shape {
    Line,
    Arc { cx: f64, cy: f64, r: f64, from: f64, to: f64, clockwise: bool },
}

struct SceneEdge {
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    shape: Shape,
}

/// Everything a worker needs to render tiles; shared read-only across threads.
pub struct Scene {
    pub generation: u64,
    nodes: Vec<SceneNode>,
    edges: Vec<SceneEdge>,
    node_cells: HashMap<(i32, i32), Vec<usize>>,
    edge_cells: HashMap<(i32, i32), Vec<usize>>,
    images: Vec<Image>,
    /// Hide class start dots: the class art marks them.
    hide_starts: bool,
}

fn cell_of(x: f64, y: f64) -> (i32, i32) {
    ((x / CELL).floor() as i32, (y / CELL).floor() as i32)
}

fn add_to_cells(cells: &mut HashMap<(i32, i32), Vec<usize>>, i: usize, x0: f64, y0: f64, x1: f64, y1: f64) {
    let (c0, r0) = cell_of(x0, y0);
    let (c1, r1) = cell_of(x1, y1);
    for cx in c0..=c1 {
        for cy in r0..=r1 {
            cells.entry((cx, cy)).or_default().push(i);
        }
    }
}

/// Centre and angles of the short SVG arc from a to b (SVG spec F.6.5, no rotation).
fn arc_geometry(ax: f64, ay: f64, bx: f64, by: f64, r: f64, clockwise: bool) -> Shape {
    let (hx, hy) = ((ax - bx) / 2.0, (ay - by) / 2.0);
    let d2 = hx * hx + hy * hy;
    if d2 == 0.0 {
        return Shape::Line;
    }
    let r = r.max(d2.sqrt());
    // large-arc is always false, so the sign is + when sweep (clockwise) is set.
    let sign = if clockwise { 1.0 } else { -1.0 };
    let coef = sign * ((r * r - d2) / d2).max(0.0).sqrt();
    let cx = coef * hy + (ax + bx) / 2.0;
    let cy = -coef * hx + (ay + by) / 2.0;
    Shape::Arc {
        cx,
        cy,
        r,
        from: (ay - cy).atan2(ax - cx),
        to: (by - cy).atan2(bx - cx),
        clockwise,
    }
}

fn to_image(p: &Pixels, dim: f32) -> Image {
    let mut data = Vec::with_capacity(p.rgba.len());
    for px in p.rgba.as_chunks::<4>().0 {
        let a = f32::from(px[3]) / 255.0;
        let f = a * dim;
        data.extend_from_slice(&[
            (f32::from(px[2]) * f) as u8,
            (f32::from(px[1]) * f) as u8,
            (f32::from(px[0]) * f) as u8,
            px[3],
        ]);
    }
    Image { width: p.width as i32, height: p.height as i32, data }
}

impl Scene {
    /// Builds the scene; `pixels` holds the decoded sprites (empty before art loads).
    pub fn new(tree: &Tree, pixels: &[Pixels], generation: u64) -> Self {
        let by_name: HashMap<&str, &Pixels> = pixels.iter().map(|p| (p.name.as_str(), p)).collect();
        let mut images = Vec::new();
        let mut index: HashMap<(String, bool), usize> = HashMap::new();
        let mut image = |name: &str, dim: bool| -> Option<usize> {
            if let Some(&i) = index.get(&(name.to_owned(), dim)) {
                return Some(i);
            }
            let p = by_name.get(name)?;
            images.push(to_image(p, if dim { 0.5 } else { 1.0 }));
            index.insert((name.to_owned(), dim), images.len() - 1);
            Some(images.len() - 1)
        };

        let mut nodes = Vec::with_capacity(tree.nodes.len());
        let mut node_cells = HashMap::new();
        for (i, n) in tree.nodes.iter().enumerate() {
            let frame = n
                .overlay
                .as_ref()
                .or_else(|| tree.overlays.get(&n.kind))
                .and_then(|o| image(&o.unalloc, false));
            let icon = if n.kind == NodeKind::ClassStart { None } else { image(&n.icon, true) };
            let reach = n.kind.art_size().1.max(n.kind.radius()) + 8.0;
            add_to_cells(&mut node_cells, i, n.x - reach, n.y - reach, n.x + reach, n.y + reach);
            nodes.push(SceneNode { x: n.x, y: n.y, kind: n.kind, icon, frame });
        }

        let mut edges = Vec::with_capacity(tree.edges.len());
        let mut edge_cells = HashMap::new();
        for (i, e) in tree.edges.iter().enumerate() {
            let (a, b) = (&tree.nodes[e.a], &tree.nodes[e.b]);
            let (shape, bulge) = match e.shape {
                EdgeShape::Line => (Shape::Line, 0.0),
                EdgeShape::Arc { r, clockwise } => {
                    let half = (a.x - b.x).hypot(a.y - b.y) / 2.0;
                    let sagitta = r - (r * r - half * half).max(0.0).sqrt();
                    (arc_geometry(a.x, a.y, b.x, b.y, r, clockwise), sagitta)
                }
            };
            let pad = bulge + 40.0;
            add_to_cells(
                &mut edge_cells,
                i,
                a.x.min(b.x) - pad,
                a.y.min(b.y) - pad,
                a.x.max(b.x) + pad,
                a.y.max(b.y) + pad,
            );
            edges.push(SceneEdge { ax: a.x, ay: a.y, bx: b.x, by: b.y, shape });
        }

        Self {
            generation,
            nodes,
            edges,
            node_cells,
            edge_cells,
            images,
            hide_starts: !tree.class_art.is_empty(),
        }
    }

    fn gather(cells: &HashMap<(i32, i32), Vec<usize>>, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<usize> {
        let (c0, r0) = cell_of(x0, y0);
        let (c1, r1) = cell_of(x1, y1);
        let mut out = Vec::new();
        for cx in c0..=c1 {
            for cy in r0..=r1 {
                if let Some(list) = cells.get(&(cx, cy)) {
                    out.extend_from_slice(list);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// A rendered tile: premultiplied BGRA rows, `stride` bytes apart.
pub struct TilePixels {
    pub data: Vec<u8>,
    pub stride: usize,
}

thread_local! {
    /// Cairo surfaces of the sprites, per worker thread and scene generation.
    static SURFACES: RefCell<(u64, HashMap<usize, cairo::ImageSurface>)> = RefCell::new((u64::MAX, HashMap::new()));
}

fn ring_color(kind: NodeKind) -> (f64, f64, f64) {
    let hex: u32 = match kind {
        NodeKind::Normal => 0x8d8672,
        NodeKind::Attribute => 0x9aa0a8,
        NodeKind::Notable => 0xc9a24a,
        NodeKind::Keystone => 0xe0b85c,
        NodeKind::Socket => 0x4fb3a9,
        NodeKind::ClassStart => 0xb8b2c8,
    };
    let c = |s: u32| f64::from((hex >> s) & 0xff) / 255.0;
    (c(16), c(8), c(0))
}

/// Renders one tile; None when it has nothing on it.
pub fn render(scene: &Arc<Scene>, key: TileKey) -> Option<TilePixels> {
    let zoom = level_zoom(key.level);
    let span = tile_span(key.level);
    let (ox, oy) = (f64::from(key.x) * span, f64::from(key.y) * span);
    let (x1, y1) = (ox + span, oy + span);

    let edges = Scene::gather(&scene.edge_cells, ox, oy, x1, y1);
    let nodes = Scene::gather(&scene.node_cells, ox, oy, x1, y1);
    if edges.is_empty() && nodes.is_empty() {
        return None;
    }

    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, TILE, TILE).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        cr.scale(zoom, zoom);
        cr.translate(-ox, -oy);
        let px = 1.0 / zoom;

        // Connection lines.
        for &i in &edges {
            let e = &scene.edges[i];
            cr.move_to(e.ax, e.ay);
            match e.shape {
                Shape::Line => cr.line_to(e.bx, e.by),
                Shape::Arc { cx, cy, r, from, to, clockwise } => {
                    if clockwise {
                        cr.arc(cx, cy, r, from, to);
                    } else {
                        cr.arc_negative(cx, cy, r, from, to);
                    }
                }
            }
        }
        cr.set_source_rgba(0x6f as f64 / 255.0, 0x66 as f64 / 255.0, 0x50 as f64 / 255.0, 0.55);
        cr.set_line_width(7.0f64.max(1.2 * px));
        cr.set_line_cap(cairo::LineCap::Round);
        let _ = cr.stroke();

        let art = zoom >= ART_ZOOM && !scene.images.is_empty();
        SURFACES.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.0 != scene.generation {
                *cache = (scene.generation, HashMap::new());
            }
            for &i in &nodes {
                let n = &scene.nodes[i];
                if art {
                    let (icon, frame) = n.kind.art_size();
                    for (image, half) in [(n.icon, icon), (n.frame, frame)] {
                        if let Some(image) = image {
                            paint(&cr, &mut cache.1, scene, image, n.x, n.y, half);
                        }
                    }
                } else {
                    if n.kind == NodeKind::ClassStart && scene.hide_starts {
                        continue;
                    }
                    cr.new_path();
                    cr.arc(n.x, n.y, n.kind.radius(), 0.0, std::f64::consts::TAU);
                    cr.set_source_rgb(0x17 as f64 / 255.0, 0x1b as f64 / 255.0, 0x24 as f64 / 255.0);
                    let _ = cr.fill_preserve();
                    let (r, g, b) = ring_color(n.kind);
                    cr.set_source_rgb(r, g, b);
                    cr.set_line_width(4.0f64.max(px));
                    let _ = cr.stroke();
                }
            }
        });
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?.to_vec();
    Some(TilePixels { data, stride })
}

fn paint(
    cr: &cairo::Context,
    cache: &mut HashMap<usize, cairo::ImageSurface>,
    scene: &Scene,
    index: usize,
    x: f64,
    y: f64,
    half: f64,
) {
    let image = &scene.images[index];
    let surface = match cache.get(&index) {
        Some(s) => s.clone(),
        None => {
            let Ok(s) = cairo::ImageSurface::create_for_data(
                image.data.clone(),
                cairo::Format::ARgb32,
                image.width,
                image.height,
                image.width * 4,
            ) else {
                return;
            };
            cache.insert(index, s.clone());
            s
        }
    };
    cr.save().ok();
    cr.translate(x - half, y - half);
    cr.scale(2.0 * half / f64::from(image.width), 2.0 * half / f64::from(image.height));
    if cr.set_source_surface(&surface, 0.0, 0.0).is_ok() {
        cr.source().set_filter(cairo::Filter::Good);
        let _ = cr.paint();
    }
    cr.restore().ok();
}
