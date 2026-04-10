/// Converts WAD image data into `slint::Image` values, and builds the
/// `Thumbnail` / `LumpRow` lists that the UI consumes.
use rwad::wad::{FLAT_DIM, Wad};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

// ---------------------------------------------------------------------------
// Palette helpers
// ---------------------------------------------------------------------------

/// Returns the first (normal-game) palette from the WAD, or a greyscale ramp.
pub fn load_palette(wad: &Wad) -> [[u8; 3]; 256] {
    if let Some(lump) = wad.find_lump("PLAYPAL") {
        if let Ok(playpal) = wad.parse_playpal(lump) {
            if let Some(pal) = playpal.palette(0) {
                return *pal;
            }
        }
    }
    std::array::from_fn(|i| [i as u8, i as u8, i as u8])
}

// ---------------------------------------------------------------------------
// Image helpers
// ---------------------------------------------------------------------------

/// Converts a row-major `Option<u8>` pixel grid (palette indices, None =
/// transparent) to a `slint::Image` with a black transparent background.
pub fn indexed_to_image(
    width: usize,
    height: usize,
    pixels: &[Option<u8>],
    palette: &[[u8; 3]; 256],
) -> Image {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, height as u32);
    let raw = buf.make_mut_slice();
    for (dst, src) in raw.iter_mut().zip(pixels.iter()) {
        match src {
            None => {
                *dst = Rgba8Pixel {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0,
                }
            }
            Some(idx) => {
                let [r, g, b] = palette[*idx as usize];
                *dst = Rgba8Pixel { r, g, b, a: 255 };
            }
        }
    }
    Image::from_rgba8(buf)
}

/// Converts a raw flat (palette indices, no transparency) to a `slint::Image`.
pub fn flat_to_image(pixels: &[u8; 4096], palette: &[[u8; 3]; 256]) -> Image {
    let dim = FLAT_DIM as u32;
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(dim, dim);
    let raw = buf.make_mut_slice();
    for (dst, &idx) in raw.iter_mut().zip(pixels.iter()) {
        let [r, g, b] = palette[idx as usize];
        *dst = Rgba8Pixel { r, g, b, a: 255 };
    }
    Image::from_rgba8(buf)
}

// ---------------------------------------------------------------------------
// Texture thumbnails
// ---------------------------------------------------------------------------

/// Renders all textures from TEXTURE1 + TEXTURE2 into `Thumbnail` structs.
///
/// Silently skips any texture that fails to parse or render.
pub fn build_texture_thumbnails(wad: &Wad) -> Vec<crate::app::ThumbnailData> {
    let palette = load_palette(wad);

    let pnames_lump = match wad.find_lump("PNAMES") {
        Some(l) => l,
        None => return vec![],
    };
    let pnames = match wad.parse_pnames(pnames_lump) {
        Ok(p) => p,
        Err(_) => return vec![],
    };

    let mut out = Vec::new();
    for tex_lump_name in &["TEXTURE1", "TEXTURE2"] {
        let Some(lump) = wad.find_lump(tex_lump_name) else {
            continue;
        };
        let Ok(textures) = wad.parse_textures(lump) else {
            continue;
        };
        for tex in textures {
            let Ok(rt) = wad.render_texture(&tex, &pnames) else {
                continue;
            };
            let image =
                indexed_to_image(rt.width as usize, rt.height as usize, &rt.pixels, &palette);
            out.push(crate::app::ThumbnailData {
                name: tex.name_str().to_owned(),
                image,
                width: rt.width as i32,
                height: rt.height as i32,
                meta: String::new(),
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Sprite / patch thumbnails
// ---------------------------------------------------------------------------

/// Collects every picture-format lump from S_START…S_END and P_START…P_END
/// namespaces (and their single-underscore variants), plus any zero-size lump
/// named like a patch that lives outside those namespaces.
pub fn build_sprite_thumbnails(wad: &Wad) -> Vec<crate::app::ThumbnailData> {
    let palette = load_palette(wad);
    let namespace_pairs = [
        ("S_START", "S_END"),
        ("SS_START", "SS_END"),
        ("P_START", "P_END"),
        ("PP_START", "PP_END"),
    ];

    let mut out = Vec::new();
    for (start, end) in &namespace_pairs {
        for lump in wad.lumps_between(start, end) {
            if lump.size == 0 {
                continue; // skip nested markers
            }
            let Ok(pic) = wad.parse_picture(lump) else {
                continue;
            };
            let image = indexed_to_image(
                pic.width as usize,
                pic.height as usize,
                &pic.pixels,
                &palette,
            );
            out.push(crate::app::ThumbnailData {
                name: lump.name_str().to_owned(),
                image,
                width: pic.width as i32,
                height: pic.height as i32,
                meta: String::new(),
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Flat thumbnails
// ---------------------------------------------------------------------------

pub fn build_flat_thumbnails(wad: &Wad) -> Vec<crate::app::ThumbnailData> {
    let palette = load_palette(wad);
    let mut out = Vec::new();
    for lump in wad.lumps_between("F_START", "F_END") {
        if lump.size == 0 {
            continue;
        }
        let Ok(flat) = wad.parse_flat(lump) else {
            continue;
        };
        let image = flat_to_image(&flat.pixels, &palette);
        out.push(crate::app::ThumbnailData {
            name: lump.name_str().to_owned(),
            image,
            width: FLAT_DIM as i32,
            height: FLAT_DIM as i32,
            meta: String::new(),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Map thumbnails
// ---------------------------------------------------------------------------

const FLAG_TWO_SIDED: u16 = 0x0004;
const FLAG_SECRET: u16 = 0x0020;

/// Builds a minimal SVG automap for the given linedefs/vertexes.
///
/// Uses a fixed `viewBox="0 0 256 256"` with 4% padding on each side.
/// Slint rasterises it at display resolution, so the result is always crisp.
fn map_to_svg(
    linedefs: &[rwad::wad::LineDef],
    vertexes: &[rwad::wad::Vertex],
) -> String {
    let min_x = vertexes.iter().map(|v| v.x as i32).min().unwrap();
    let max_x = vertexes.iter().map(|v| v.x as i32).max().unwrap();
    let min_y = vertexes.iter().map(|v| v.y as i32).min().unwrap();
    let max_y = vertexes.iter().map(|v| v.y as i32).max().unwrap();

    let map_w = (max_x - min_x) as f64;
    let map_h = (max_y - min_y) as f64;
    let size = 256.0_f64;
    let padding = (size * 0.04).ceil();
    let usable = size - 2.0 * padding;
    let scale = if map_w == 0.0 || map_h == 0.0 {
        1.0
    } else {
        usable / map_w.max(map_h)
    };

    let to_svg = |vx: i16, vy: i16| -> (f64, f64) {
        let x = (vx as i32 - min_x) as f64 * scale + padding;
        // SVG y-axis is flipped relative to Doom's coordinate system.
        let y = (max_y - vy as i32) as f64 * scale + padding;
        (x, y)
    };

    let mut svg = String::with_capacity(linedefs.len() * 80 + 256);
    svg.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">"##);
    svg.push_str(r##"<rect width="256" height="256" fill="#111820"/>"##);

    for ld in linedefs {
        let Some(va) = vertexes.get(ld.v1 as usize) else {
            continue;
        };
        let Some(vb) = vertexes.get(ld.v2 as usize) else {
            continue;
        };
        let (x1, y1) = to_svg(va.x, va.y);
        let (x2, y2) = to_svg(vb.x, vb.y);

        let color = if ld.flags & FLAG_SECRET != 0 {
            "#ffd700" // gold
        } else if ld.flags & FLAG_TWO_SIDED != 0 {
            "#505050" // dark grey
        } else {
            "#c8c8c8" // white
        };

        svg.push_str(&format!(
            r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="{color}" stroke-width="1"/>"#
        ));
    }

    svg.push_str("</svg>");
    svg
}

pub fn build_map_thumbnails(wad: &Wad) -> Vec<crate::app::ThumbnailData> {
    let mut out = Vec::new();
    for map_lumps in wad.all_maps() {
        let name = map_lumps.marker.name_str().to_owned();
        let Ok(linedefs) = wad.parse_linedefs(map_lumps.linedefs) else {
            continue;
        };
        let Ok(vertexes) = wad.parse_vertexes(map_lumps.vertexes) else {
            continue;
        };
        if vertexes.is_empty() || linedefs.is_empty() {
            continue;
        }

        let svg = map_to_svg(&linedefs, &vertexes);
        let image = slint::Image::load_from_svg_data(svg.as_bytes()).unwrap_or_default();
        let meta = format!("{} linedefs · {} vertices", linedefs.len(), vertexes.len());

        out.push(crate::app::ThumbnailData {
            name,
            image,
            width: 0,
            height: 0,
            meta,
        });
    }
    out
}
