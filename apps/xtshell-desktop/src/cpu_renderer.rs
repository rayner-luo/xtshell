//! CPU rasterizer for the software rendering path.
//!
//! It consumes egui's tessellated clipped meshes and renders them into the
//! premultiplied-sRGBA framebuffer later presented by softbuffer.

use std::collections::HashMap;

use egui::epaint::textures::{TextureFilter, TextureWrapMode};
use egui::epaint::{ImageData, Mesh, Primitive};
use egui::{ClippedPrimitive, Color32, Rect, TextureId, TexturesDelta};

const EPS: f32 = 0.01;

struct CpuTexture {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
    options: egui::TextureOptions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ClipRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl ClipRect {
    fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
}

struct Quad {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    uv_tl: [f32; 2],
    uv_tr: [f32; 2],
    uv_bl: [f32; 2],
    uv_br: [f32; 2],
    color: [u8; 4],
}

struct RVert {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    color: [u8; 4],
}

pub(crate) struct CpuRenderer {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
    textures: HashMap<TextureId, CpuTexture>,
}

impl CpuRenderer {
    pub(crate) fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            pixels: Vec::new(),
            textures: HashMap::new(),
        }
    }

    pub(crate) fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub(crate) fn apply_textures(&mut self, delta: &mut TexturesDelta) {
        // TexturesDelta::drop asserts that every delta was consumed, so drain
        // the maps instead of borrowing them.
        for (id, deltas) in delta.set.drain() {
            for delta in deltas {
                let ImageData::Color(image) = delta.image;
                let width = image.width();
                let height = image.height();
                let pixels: Vec<[u8; 4]> = image
                    .pixels()
                    .iter()
                    .map(|color| color_bytes(*color))
                    .collect();
                let Some(pos) = delta.pos else {
                    self.textures.insert(
                        id,
                        CpuTexture {
                            width,
                            height,
                            pixels,
                            options: delta.options,
                        },
                    );
                    continue;
                };
                let Some(texture) = self.textures.get_mut(&id) else {
                    continue;
                };
                texture.options = delta.options;
                if pos[0] + width > texture.width || pos[1] + height > texture.height {
                    continue;
                }
                for y in 0..height {
                    let src_start = y * width;
                    let dst_start = (pos[1] + y) * texture.width + pos[0];
                    let src = &pixels[src_start..src_start + width];
                    let dst = &mut texture.pixels[dst_start..dst_start + width];
                    dst.copy_from_slice(src);
                }
            }
        }
        for id in delta.free.drain() {
            self.textures.remove(&id);
        }
    }

    pub(crate) fn render(
        &mut self,
        width: usize,
        height: usize,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
        clear_color: [u8; 3],
    ) {
        if width == 0 || height == 0 {
            return;
        }
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.pixels.resize(width * height, 0);
        }
        let background =
            ((clear_color[0] as u32) << 16) | ((clear_color[1] as u32) << 8) | clear_color[2] as u32;
        self.pixels.fill(background);

        let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            pixels_per_point
        } else {
            1.0
        };
        let textures = &self.textures;
        let pixels = &mut self.pixels;
        for clipped in primitives {
            let clip = clip_rect(
                clipped.clip_rect,
                ppp,
                width as f32,
                height as f32,
            );
            if clip.is_empty() {
                continue;
            }
            let Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            draw_mesh(pixels, width, height, clip, mesh, ppp, textures);
        }
    }
}

fn color_bytes(color: Color32) -> [u8; 4] {
    [color[0], color[1], color[2], color[3]]
}

fn clip_rect(rect: Rect, ppp: f32, screen_w: f32, screen_h: f32) -> ClipRect {
    let x0 = (rect.min.x * ppp).round().clamp(0.0, screen_w) as usize;
    let y0 = (rect.min.y * ppp).round().clamp(0.0, screen_h) as usize;
    let x1 = (rect.max.x * ppp).round().clamp(x0 as f32, screen_w) as usize;
    let y1 = (rect.max.y * ppp).round().clamp(y0 as f32, screen_h) as usize;
    ClipRect { x0, y0, x1, y1 }
}

fn draw_mesh(
    pixels: &mut [u32],
    width: usize,
    height: usize,
    clip: ClipRect,
    mesh: &Mesh,
    ppp: f32,
    textures: &HashMap<TextureId, CpuTexture>,
) {
    let vertices = &mesh.vertices;
    let indices = &mesh.indices;
    let texture = textures.get(&mesh.texture_id);
    let mut i = 0usize;
    while i + 2 < indices.len() {
        if i + 5 < indices.len() {
            if let Some(quad) = try_quad(vertices, &indices[i..i + 6], ppp) {
                draw_quad(pixels, width, height, clip, &quad, texture);
                i += 6;
                continue;
            }
        }
        let a = indices[i] as usize;
        let b = indices[i + 1] as usize;
        let c = indices[i + 2] as usize;
        if a < vertices.len() && b < vertices.len() && c < vertices.len() {
            draw_triangle(
                pixels,
                width,
                height,
                clip,
                vertex_to_rvert(&vertices[a], ppp),
                vertex_to_rvert(&vertices[b], ppp),
                vertex_to_rvert(&vertices[c], ppp),
                texture,
            );
        }
        i += 3;
    }
}

fn vertex_to_rvert(vertex: &egui::epaint::Vertex, ppp: f32) -> RVert {
    RVert {
        x: vertex.pos.x * ppp,
        y: vertex.pos.y * ppp,
        u: vertex.uv.x,
        v: vertex.uv.y,
        color: color_bytes(vertex.color),
    }
}

fn try_quad(vertices: &[egui::epaint::Vertex], indices: &[u32], ppp: f32) -> Option<Quad> {
    if indices.len() != 6 {
        return None;
    }
    let mut unique = [usize::MAX; 4];
    let mut count = 0usize;
    for &raw in indices {
        let index = raw as usize;
        if index >= vertices.len() {
            return None;
        }
        if !unique[..count].contains(&index) {
            if count == 4 {
                return None;
            }
            unique[count] = index;
            count += 1;
        }
    }
    if count != 4 {
        return None;
    }
    let first_color = color_bytes(vertices[unique[0]].color);
    let mut points = [(0.0f32, 0.0f32, [0.0f32; 2]); 4];
    for (slot, &index) in unique.iter().enumerate() {
        let vertex = &vertices[index];
        if color_bytes(vertex.color) != first_color {
            return None;
        }
        points[slot] = (
            vertex.pos.x * ppp,
            vertex.pos.y * ppp,
            [vertex.uv.x, vertex.uv.y],
        );
    }
    let min_x = points.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_x = points.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
    let min_y = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_y = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    let w = max_x - min_x;
    let h = max_y - min_y;
    if !(w > EPS && h > EPS) {
        return None;
    }
    let mut uv_tl = None;
    let mut uv_tr = None;
    let mut uv_bl = None;
    let mut uv_br = None;
    for &(x, y, uv) in &points {
        let left = (x - min_x).abs() <= EPS;
        let right = (x - max_x).abs() <= EPS;
        let top = (y - min_y).abs() <= EPS;
        let bottom = (y - max_y).abs() <= EPS;
        if left && top && uv_tl.is_none() {
            uv_tl = Some(uv);
        } else if right && top && uv_tr.is_none() {
            uv_tr = Some(uv);
        } else if left && bottom && uv_bl.is_none() {
            uv_bl = Some(uv);
        } else if right && bottom && uv_br.is_none() {
            uv_br = Some(uv);
        } else {
            return None;
        }
    }
    let (Some(uv_tl), Some(uv_tr), Some(uv_bl), Some(uv_br)) = (uv_tl, uv_tr, uv_bl, uv_br)
    else {
        return None;
    };
    // Verify the two triangles truly partition the axis-aligned rectangle.
    let p: Vec<(f32, f32)> = indices
        .iter()
        .map(|&raw| {
            let idx = raw as usize;
            let v = &vertices[idx];
            (v.pos.x * ppp, v.pos.y * ppp)
        })
        .collect();
    let cross = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let area = cross(p[0], p[1], p[2]).abs() + cross(p[3], p[4], p[5]).abs();
    let expected = 2.0 * w * h;
    if (area - expected).abs() > expected * 0.01 + 0.05 {
        return None;
    }
    Some(Quad {
        x0: min_x,
        y0: min_y,
        x1: max_x,
        y1: max_y,
        uv_tl,
        uv_tr,
        uv_bl,
        uv_br,
        color: first_color,
    })
}

fn draw_quad(
    pixels: &mut [u32],
    width: usize,
    height: usize,
    clip: ClipRect,
    quad: &Quad,
    texture: Option<&CpuTexture>,
) {
    let x_start = ((quad.x0 - 0.5).ceil() as i64).max(clip.x0 as i64) as usize;
    let x_end = ((quad.x1 - 0.5).ceil() as i64)
        .min(clip.x1 as i64)
        .max(x_start as i64) as usize;
    let y_start = ((quad.y0 - 0.5).ceil() as i64).max(clip.y0 as i64) as usize;
    let y_end = ((quad.y1 - 0.5).ceil() as i64)
        .min(clip.y1 as i64)
        .max(y_start as i64) as usize;
    let _ = height;
    if x_end <= x_start || y_end <= y_start {
        return;
    }
    let uvs_equal = uv_close(quad.uv_tl, quad.uv_tr)
        && uv_close(quad.uv_tl, quad.uv_bl)
        && uv_close(quad.uv_tl, quad.uv_br);
    if uvs_equal || texture.is_none() {
        let sample = if texture.is_none() {
            [255, 255, 255, 255]
        } else {
            sample_texture(texture, quad.uv_tl[0], quad.uv_tl[1])
        };
        let color = multiply_colors(quad.color, sample);
        blend_rect(pixels, width, x_start, x_end, y_start, y_end, color);
        return;
    }
    let inv_w = 1.0 / (quad.x1 - quad.x0);
    let inv_h = 1.0 / (quad.y1 - quad.y0);
    for y in y_start..y_end {
        let ty = ((y as f32 + 0.5) - quad.y0) * inv_h;
        let row = y * width;
        for x in x_start..x_end {
            let tx = ((x as f32 + 0.5) - quad.x0) * inv_w;
            let u = lerp(lerp(quad.uv_tl[0], quad.uv_tr[0], tx), lerp(quad.uv_bl[0], quad.uv_br[0], tx), ty);
            let v = lerp(lerp(quad.uv_tl[1], quad.uv_tr[1], tx), lerp(quad.uv_bl[1], quad.uv_br[1], tx), ty);
            let sample = sample_texture(texture, u, v);
            let color = multiply_colors(quad.color, sample);
            if color[3] != 0 {
                let dst = pixels[row + x];
                pixels[row + x] = blend_color(dst, color);
            }
        }
    }
}

fn draw_triangle(
    pixels: &mut [u32],
    width: usize,
    height: usize,
    clip: ClipRect,
    v0: RVert,
    mut v1: RVert,
    mut v2: RVert,
    texture: Option<&CpuTexture>,
) {
    let mut area = edge(v0.x, v0.y, v1.x, v1.y, v2.x, v2.y);
    if area.abs() < 1e-6 {
        return;
    }
    if area < 0.0 {
        std::mem::swap(&mut v1, &mut v2);
        area = -area;
    }
    let min_x = v0.x.min(v1.x).min(v2.x);
    let max_x = v0.x.max(v1.x).max(v2.x);
    let min_y = v0.y.min(v1.y).min(v2.y);
    let max_y = v0.y.max(v1.y).max(v2.y);
    let x_start = ((min_x - 0.5).ceil() as i64).max(clip.x0 as i64) as usize;
    let x_end = ((max_x - 0.5).ceil() as i64)
        .min(clip.x1 as i64)
        .max(x_start as i64) as usize;
    let y_start = ((min_y - 0.5).ceil() as i64).max(clip.y0 as i64) as usize;
    let y_end = ((max_y - 0.5).ceil() as i64)
        .min(clip.y1 as i64)
        .max(y_start as i64) as usize;
    let _ = height;
    if x_end <= x_start || y_end <= y_start {
        return;
    }
    let uniform_color = v0.color == v1.color && v0.color == v2.color;
    for y in y_start..y_end {
        let py = y as f32 + 0.5;
        let row = y * width;
        for x in x_start..x_end {
            let px = x as f32 + 0.5;
            let w0 = edge(v1.x, v1.y, v2.x, v2.y, px, py) / area;
            let w1 = edge(v2.x, v2.y, v0.x, v0.y, px, py) / area;
            let w2 = edge(v0.x, v0.y, v1.x, v1.y, px, py) / area;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let u = w0 * v0.u + w1 * v1.u + w2 * v2.u;
            let v = w0 * v0.v + w1 * v1.v + w2 * v2.v;
            let sample = sample_texture(texture, u, v);
            let color = if uniform_color {
                multiply_colors(v0.color, sample)
            } else {
                let mut c = [0u8; 4];
                for channel in 0..4 {
                    let value = w0 * v0.color[channel] as f32
                        + w1 * v1.color[channel] as f32
                        + w2 * v2.color[channel] as f32;
                    let sampled = sample[channel] as f32 / 255.0;
                    c[channel] = (value * sampled + 0.5).clamp(0.0, 255.0) as u8;
                }
                c
            };
            if color[3] != 0 {
                let dst = pixels[row + x];
                pixels[row + x] = blend_color(dst, color);
            }
        }
    }
}

fn edge(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

fn uv_close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-5 && (a[1] - b[1]).abs() <= 1e-5
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend_rect(
    pixels: &mut [u32],
    width: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    color: [u8; 4],
) {
    if color[3] == 0 {
        return;
    }
    let packed = pack_rgb(color[0], color[1], color[2]);
    if color[3] == 255 {
        for y in y0..y1 {
            let row = y * width;
            pixels[row + x0..row + x1].fill(packed);
        }
        return;
    }
    for y in y0..y1 {
        let row = y * width;
        for x in x0..x1 {
            pixels[row + x] = blend_color(pixels[row + x], color);
        }
    }
}

fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

fn multiply_colors(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    [
        ((a[0] as u16 * b[0] as u16 + 127) / 255) as u8,
        ((a[1] as u16 * b[1] as u16 + 127) / 255) as u8,
        ((a[2] as u16 * b[2] as u16 + 127) / 255) as u8,
        ((a[3] as u16 * b[3] as u16 + 127) / 255) as u8,
    ]
}

fn blend_color(dst: u32, src: [u8; 4]) -> u32 {
    if src[3] == 0 {
        return dst;
    }
    if src[3] == 255 {
        return pack_rgb(src[0], src[1], src[2]);
    }
    let inv = 255 - src[3] as u32;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let r = (src[0] as u32 + (dr * inv + 127) / 255).min(255);
    let g = (src[1] as u32 + (dg * inv + 127) / 255).min(255);
    let b = (src[2] as u32 + (db * inv + 127) / 255).min(255);
    pack_rgb(r as u8, g as u8, b as u8)
}

fn wrap_coord(coord: i32, len: usize, mode: TextureWrapMode) -> usize {
    if len == 0 {
        return 0;
    }
    let len = len as i32;
    match mode {
        TextureWrapMode::ClampToEdge => coord.clamp(0, len - 1) as usize,
        TextureWrapMode::Repeat => coord.rem_euclid(len) as usize,
        TextureWrapMode::MirroredRepeat => {
            let period = len * 2;
            let phase = coord.rem_euclid(period);
            (if phase < len { phase } else { period - 1 - phase }) as usize
        }
    }
}

fn sample_texture(texture: Option<&CpuTexture>, u: f32, v: f32) -> [u8; 4] {
    let Some(texture) = texture else {
        return [255, 255, 255, 255];
    };
    if texture.width == 0 || texture.height == 0 {
        return [255, 255, 255, 255];
    }
    let linear = texture.options.magnification == TextureFilter::Linear
        || texture.options.minification == TextureFilter::Linear;
    let u = if u.is_finite() { u } else { 0.0 };
    let v = if v.is_finite() { v } else { 0.0 };
    if !linear {
        let x = wrap_coord((u * texture.width as f32).floor() as i32, texture.width, texture.options.wrap_mode);
        let y = wrap_coord((v * texture.height as f32).floor() as i32, texture.height, texture.options.wrap_mode);
        return texture.pixels[y * texture.width + x];
    }
    let x = u * texture.width as f32 - 0.5;
    let y = v * texture.height as f32 - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let ix0 = wrap_coord(x0, texture.width, texture.options.wrap_mode);
    let ix1 = wrap_coord(x0 + 1, texture.width, texture.options.wrap_mode);
    let iy0 = wrap_coord(y0, texture.height, texture.options.wrap_mode);
    let iy1 = wrap_coord(y0 + 1, texture.height, texture.options.wrap_mode);
    let c00 = texture.pixels[iy0 * texture.width + ix0];
    let c10 = texture.pixels[iy0 * texture.width + ix1];
    let c01 = texture.pixels[iy1 * texture.width + ix0];
    let c11 = texture.pixels[iy1 * texture.width + ix1];
    let mut out = [0u8; 4];
    for i in 0..4 {
        let top = c00[i] as f32 + (c10[i] as f32 - c00[i] as f32) * fx;
        let bottom = c01[i] as f32 + (c11[i] as f32 - c01[i] as f32) * fx;
        out[i] = (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{ImageDelta, Vertex};
    use egui::Pos2;

    fn white_mesh(vertices: Vec<Vertex>, indices: Vec<u32>, texture_id: TextureId) -> ClippedPrimitive {
        let mut mesh = Mesh::default();
        mesh.vertices = vertices;
        mesh.indices = indices;
        mesh.texture_id = texture_id;
        ClippedPrimitive {
            clip_rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0)),
            primitive: Primitive::Mesh(mesh),
        }
    }

    fn solid_rect(x0: f32, y0: f32, x1: f32, y1: f32, color: Color32) -> ClippedPrimitive {
        let vertices = vec![
            Vertex { pos: Pos2::new(x0, y0), uv: Pos2::new(0.0, 0.0), color },
            Vertex { pos: Pos2::new(x1, y0), uv: Pos2::new(0.0, 0.0), color },
            Vertex { pos: Pos2::new(x0, y1), uv: Pos2::new(0.0, 0.0), color },
            Vertex { pos: Pos2::new(x1, y1), uv: Pos2::new(0.0, 0.0), color },
        ];
        white_mesh(vertices, vec![0, 1, 2, 1, 3, 2], TextureId::default())
    }

    #[test]
    fn draws_clipped_solid_rect() {
        let mut renderer = CpuRenderer::new();
        renderer.render(
            10,
            10,
            &[solid_rect(-2.0, -2.0, 5.0, 4.0, Color32::from_rgb(10, 20, 30))],
            1.0,
            [0, 0, 0],
        );
        let pixels = renderer.pixels();
        assert_eq!(pixels[0], pack_rgb(10, 20, 30));
        assert_eq!(pixels[4], pack_rgb(10, 20, 30));
        assert_eq!(pixels[5], 0);
        assert_eq!(pixels[10 * 3 + 0], pack_rgb(10, 20, 30));
        assert_eq!(pixels[10 * 4], 0);
    }

    #[test]
    fn blends_alpha_and_samples_texture() {
        let mut renderer = CpuRenderer::new();
        let mut delta = TexturesDelta::default();
        let image = egui::ColorImage::new(
            [1, 1],
            vec![Color32::from_rgba_unmultiplied(255, 0, 0, 128)],
        );
        delta.push(
            TextureId::Managed(1),
            ImageDelta::full(ImageData::Color(std::sync::Arc::new(image)), egui::TextureOptions::NEAREST),
        );
        renderer.apply_textures(&mut delta);
        let vertices = vec![
            Vertex { pos: Pos2::new(0.0, 0.0), uv: Pos2::new(0.0, 0.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(2.0, 0.0), uv: Pos2::new(1.0, 0.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(0.0, 2.0), uv: Pos2::new(0.0, 1.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(2.0, 2.0), uv: Pos2::new(1.0, 1.0), color: Color32::WHITE },
        ];
        let mesh = white_mesh(vertices, vec![0, 1, 2, 1, 3, 2], TextureId::Managed(1));
        // Blue background so alpha blending is visible.
        renderer.render(4, 4, &[], 1.0, [0, 0, 255]);
        renderer.render(4, 4, &[mesh], 1.0, [0, 0, 255]);
        let pixel = renderer.pixels()[0];
        let r = (pixel >> 16) & 0xff;
        let g = (pixel >> 8) & 0xff;
        let b = pixel & 0xff;
        assert_eq!(r, 128);
        assert_eq!(g, 0);
        assert_eq!(b, 127);
    }

    #[test]
    fn applies_dpi_scale_and_partial_texture_update() {
        let mut renderer = CpuRenderer::new();
        let mut delta = TexturesDelta::default();
        let image = egui::ColorImage::new(
            [2, 1],
            vec![Color32::from_rgb(255, 0, 0), Color32::from_rgb(0, 255, 0)],
        );
        delta.push(
            TextureId::Managed(2),
            ImageDelta::full(ImageData::Color(std::sync::Arc::new(image)), egui::TextureOptions::NEAREST),
        );
        renderer.apply_textures(&mut delta);
        let one = egui::ColorImage::new([1, 1], vec![Color32::from_rgb(0, 0, 255)]);
        delta.push(
            TextureId::Managed(2),
            ImageDelta::partial(
                [1, 0],
                ImageData::Color(std::sync::Arc::new(one)),
                egui::TextureOptions::NEAREST,
            ),
        );
        renderer.apply_textures(&mut delta);
        let vertices = vec![
            Vertex { pos: Pos2::new(0.0, 0.0), uv: Pos2::new(0.0, 0.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(1.0, 0.0), uv: Pos2::new(0.5, 0.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(0.0, 1.0), uv: Pos2::new(0.0, 1.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(1.0, 1.0), uv: Pos2::new(0.5, 1.0), color: Color32::WHITE },
        ];
        let mesh = white_mesh(vertices, vec![0, 1, 2, 1, 3, 2], TextureId::Managed(2));
        renderer.render(4, 4, &[mesh], 2.0, [0, 0, 0]);
        assert_eq!(renderer.pixels()[0], pack_rgb(255, 0, 0));
        let second = egui::ColorImage::new([1, 1], vec![Color32::from_rgb(0, 0, 255)]);
        delta.push(
            TextureId::Managed(2),
            ImageDelta::full(ImageData::Color(std::sync::Arc::new(second)), egui::TextureOptions::NEAREST),
        );
        renderer.apply_textures(&mut delta);
        let vertices = vec![
            Vertex { pos: Pos2::new(0.0, 0.0), uv: Pos2::new(0.0, 0.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(1.0, 0.0), uv: Pos2::new(1.0, 0.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(0.0, 1.0), uv: Pos2::new(0.0, 1.0), color: Color32::WHITE },
            Vertex { pos: Pos2::new(1.0, 1.0), uv: Pos2::new(1.0, 1.0), color: Color32::WHITE },
        ];
        let mesh = white_mesh(vertices, vec![0, 1, 2, 1, 3, 2], TextureId::Managed(2));
        renderer.render(4, 4, &[mesh], 2.0, [0, 0, 0]);
        assert_eq!(renderer.pixels()[0], pack_rgb(0, 0, 255));
    }
}
