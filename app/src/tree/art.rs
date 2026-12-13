//! Tree artwork: decodes the WebP sprite sheets in `TreeData/<version>/` and
//! cuts the requested sprites into GPU textures.
//!
//! Decoding runs on a worker thread (`decode`); only turning pixels into
//! textures (`into_textures`) happens on the main thread.

use super::data::{Sprite, Tree};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// RGBA pixels of one sprite, ready to become a texture.
pub struct Pixels {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Straight (not premultiplied) RGBA.
    pub rgba: Vec<u8>,
    /// Successively halved copies, so zoomed-out drawing stays smooth
    /// (GTK 4.14 draws scaled textures slowly, so we scale on the CPU once).
    pub mips: Vec<Mip>,
}

pub struct Mip {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Halves an image with an alpha-weighted 2x2 box filter.
fn halve(width: u32, height: u32, rgba: &[u8]) -> Mip {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let sx = (x * 2 + dx).min(width - 1);
                let sy = (y * 2 + dy).min(height - 1);
                let i = ((sy * width + sx) * 4) as usize;
                let a = u32::from(rgba[i + 3]);
                for c in 0..3 {
                    sum[c] += u32::from(rgba[i + c]) * a;
                }
                sum[3] += a;
            }
            let o = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                out[o + c] = sum[c].checked_div(sum[3]).unwrap_or(0) as u8;
            }
            out[o + 3] = (sum[3] / 4) as u8;
        }
    }
    Mip { width: w, height: h, rgba: out }
}

fn mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<Mip> {
    let mut chain: Vec<Mip> = Vec::new();
    let (mut w, mut h) = (width, height);
    while w.max(h) > 24 {
        let next = match chain.last() {
            Some(m) => halve(m.width, m.height, &m.rgba),
            None => halve(w, h, rgba),
        };
        (w, h) = (next.width, next.height);
        chain.push(next);
    }
    chain
}

/// Sprites the base tree needs: node icons, frames, background and centre ring.
pub fn base_sprites(tree: &Tree) -> Vec<String> {
    let mut names: HashSet<String> = HashSet::new();
    for node in &tree.nodes {
        names.insert(node.icon.clone());
        if let Some(o) = &node.overlay {
            names.extend([o.alloc.clone(), o.path.clone(), o.unalloc.clone()]);
        }
    }
    for o in tree.overlays.values() {
        names.extend([o.alloc.clone(), o.path.clone(), o.unalloc.clone()]);
    }
    names.extend(["Background2", "BGTree", "BGTreeActive"].map(String::from));
    names.into_iter().filter(|n| tree.sprites.contains_key(n)).collect()
}

/// Folder holding the sprite sheets for this tree.
pub fn sheet_dir(tree: &Tree) -> PathBuf {
    crate::engine::engine_dir().join("TreeData").join(&tree.version)
}

/// Looks up the sprites to load, skipping unknown names.
pub fn wanted(tree: &Tree, names: &[String]) -> Vec<(String, Sprite)> {
    names
        .iter()
        .filter_map(|n| tree.sprites.get(n).map(|s| (n.clone(), s.clone())))
        .collect()
}

/// Decodes each needed sheet once and crops the sprites out of it.
pub fn decode(dir: &Path, wanted: Vec<(String, Sprite)>) -> Result<Vec<Pixels>, String> {
    let mut by_sheet: HashMap<String, Vec<(String, Sprite)>> = HashMap::new();
    for (name, sprite) in wanted {
        by_sheet.entry(sprite.sheet.clone()).or_default().push((name, sprite));
    }

    let mut out = Vec::new();
    for (sheet, sprites) in by_sheet {
        let path = dir.join(&sheet);
        let (sheet_w, sheet_h, rgba) = decode_webp(&path)?;
        for (name, s) in sprites {
            if s.w == 0 || s.h == 0 || s.x + s.w > sheet_w || s.y + s.h > sheet_h {
                continue;
            }
            let mut px = Vec::with_capacity((s.w * s.h * 4) as usize);
            for row in s.y..s.y + s.h {
                let start = ((row * sheet_w + s.x) * 4) as usize;
                px.extend_from_slice(&rgba[start..start + (s.w * 4) as usize]);
            }
            let mips = mip_chain(s.w, s.h, &px);
            out.push(Pixels { name, width: s.w, height: s.h, rgba: px, mips });
        }
    }
    Ok(out)
}

fn decode_webp(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| err(&e))?;
    let mut decoder =
        image_webp::WebPDecoder::new(std::io::BufReader::new(file)).map_err(|e| err(&e))?;
    let (w, h) = decoder.dimensions();
    let size = decoder.output_buffer_size().ok_or_else(|| err(&"image too large"))?;
    let mut buf = vec![0u8; size];
    decoder.read_image(&mut buf).map_err(|e| err(&e))?;
    let rgba = if decoder.has_alpha() {
        buf
    } else {
        buf.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect()
    };
    Ok((w, h, rgba))
}

/// Textures per sprite: full size first, then each halved copy.
pub fn textures(pixels: &[Pixels]) -> HashMap<String, Vec<gdk::Texture>> {
    let texture = |w: u32, h: u32, rgba: &[u8]| -> gdk::Texture {
        gdk::MemoryTexture::new(
            w as i32,
            h as i32,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from(rgba),
            (w * 4) as usize,
        )
        .upcast()
    };
    pixels
        .iter()
        .map(|p| {
            let mut chain = vec![texture(p.width, p.height, &p.rgba)];
            chain.extend(p.mips.iter().map(|m| texture(m.width, m.height, &m.rgba)));
            (p.name.clone(), chain)
        })
        .collect()
}

/// The smallest texture of a chain still at least `pixels` wide.
pub fn pick(chain: &[gdk::Texture], pixels: f64) -> Option<&gdk::Texture> {
    chain.iter().rev().find(|t| f64::from(t.width()) >= pixels).or(chain.first())
}
