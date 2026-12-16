//! Software renderer for a libghostty-vt snapshot: cells, styles, cursor, and
//! Kitty graphics image placements composited to an RGBA canvas.

use std::collections::HashMap;

use fontdue::{Font, FontSettings};
use unicode_width::UnicodeWidthChar;

use crate::error::{Error, Result};
use crate::vt::{
    Cell, ImageData, Placement, Rgb, STYLE_BOLD, STYLE_FAINT, STYLE_INVERSE, STYLE_INVISIBLE,
    STYLE_OVERLINE, STYLE_STRIKETHROUGH, Snapshot,
};

const FONT_BYTES: &[u8] = include_bytes!("../assets/JetBrainsMonoNerdFontMono-Regular.ttf");

/// A rendered RGBA image ready for PNG encoding.
#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Render a terminal snapshot into an RGBA image.
pub struct Renderer {
    font: Font,
    font_size: f32,
    cell_width: u32,
    cell_height: u32,
    glyphs: HashMap<char, (fontdue::Metrics, Vec<u8>)>,
}

impl Renderer {
    pub fn new(cell_width: u32, cell_height: u32, font_size: f32) -> Result<Self> {
        let font = Font::from_bytes(FONT_BYTES, FontSettings::default())
            .map_err(|error| Error::Other(format!("failed to load embedded font: {error}")))?;
        Ok(Self {
            font,
            font_size: font_size.max(4.0),
            cell_width: cell_width.max(1),
            cell_height: cell_height.max(1),
            glyphs: HashMap::new(),
        })
    }

    pub fn render(&mut self, snapshot: &Snapshot) -> Result<RgbaImage> {
        let width = u32::from(snapshot.cols).saturating_mul(self.cell_width);
        let height = u32::from(snapshot.rows).saturating_mul(self.cell_height);
        if width == 0 || height == 0 {
            return Err(Error::Other("terminal has zero size".to_string()));
        }
        let mut canvas = Canvas::new(width, height, snapshot.background);

        // Layer 0: below the cell backgrounds.
        self.draw_images(&mut canvas, snapshot, |layer| layer <= 0);

        // Cell backgrounds.
        for y in 0..snapshot.rows {
            for x in 0..snapshot.cols {
                let Some(cell) = cell_at(snapshot, x, y) else {
                    continue;
                };
                let (_, bg) = effective_colors(cell, snapshot.background, snapshot.foreground);
                let rect = self.cell_rect(i32::from(x), i32::from(y));
                canvas.fill_rect(rect.0, rect.1, rect.2, rect.3, bg);
            }
        }

        // Layer 1: below text, above cell backgrounds. Virtual Kitty
        // placeholders (z = -1) live here.
        self.draw_images(&mut canvas, snapshot, |layer| layer == 1);

        // Text, decorations and the cursor.
        for y in 0..snapshot.rows {
            for x in 0..snapshot.cols {
                let Some(cell) = cell_at(snapshot, x, y) else {
                    continue;
                };
                self.draw_cell(&mut canvas, snapshot, cell, x, y);
            }
        }
        self.draw_cursor(&mut canvas, snapshot);

        // Layer 2: above text.
        self.draw_images(&mut canvas, snapshot, |layer| layer >= 2);

        Ok(RgbaImage {
            width,
            height,
            pixels: canvas.pixels,
        })
    }

    fn cell_rect(&self, col: i32, row: i32) -> (i32, i32, u32, u32) {
        (
            col.saturating_mul(self.cell_width as i32),
            row.saturating_mul(self.cell_height as i32),
            self.cell_width,
            self.cell_height,
        )
    }

    fn draw_cell(&mut self, canvas: &mut Canvas, snapshot: &Snapshot, cell: &Cell, x: u16, y: u16) {
        let (fg, bg) = effective_colors(cell, snapshot.background, snapshot.foreground);
        let text = cell.text.as_str();
        if text.contains('\u{10EEEE}') {
            return;
        }
        let cursor_cell = snapshot.cursor_visible
            && snapshot.cursor_viewport_has_value
            && snapshot.cursor_x == x
            && snapshot.cursor_y == y;
        let is_block_cursor = cursor_cell && snapshot.cursor_style == 1;
        let (fg, bg) = if is_block_cursor { (bg, fg) } else { (fg, bg) };
        let (cell_x, cell_y, _, _) = self.cell_rect(i32::from(x), i32::from(y));
        if is_block_cursor {
            canvas.fill_rect(cell_x, cell_y, self.cell_width, self.cell_height, bg);
        }
        let invisible = cell.flags & STYLE_INVISIBLE != 0;
        if !invisible && !text.trim().is_empty() {
            let fg = if cell.flags & STYLE_FAINT != 0 {
                blend_color(fg, bg, 0.55)
            } else {
                fg
            };
            self.draw_text(
                canvas,
                text,
                cell_x,
                cell_y,
                fg,
                cell.flags & STYLE_BOLD != 0,
            );
        }
        if cell.flags & STYLE_STRIKETHROUGH != 0 {
            let y = cell_y + (self.cell_height as i32) / 2;
            canvas.fill_rect(cell_x, y, self.cell_width, 1, fg);
        }
        if cell.flags & STYLE_OVERLINE != 0 {
            canvas.fill_rect(cell_x, cell_y, self.cell_width, 1, fg);
        }
        if cell.underline != 0 {
            let y = cell_y + self.cell_height as i32 - 2;
            canvas.fill_rect(cell_x, y, self.cell_width, 1, fg);
        }
    }

    fn draw_text(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        cell_x: i32,
        cell_y: i32,
        color: Rgb,
        bold: bool,
    ) {
        let line_metrics = self.font.horizontal_line_metrics(self.font_size);
        let (ascent, descent) = match line_metrics {
            Some(metrics) => (metrics.ascent, metrics.descent),
            None => (self.font_size * 0.8, -self.font_size * 0.2),
        };
        let baseline =
            cell_y as f32 + (self.cell_height as f32 - (ascent - descent)) / 2.0 + ascent;
        let mut pen_x = cell_x as f32;
        for ch in text.chars() {
            let (metrics, bitmap) = self
                .glyphs
                .entry(ch)
                .or_insert_with(|| self.font.rasterize(ch, self.font_size))
                .clone();
            if ch.width().unwrap_or(1) == 0 && metrics.advance_width == 0.0 {
                continue;
            }
            if metrics.width > 0 && metrics.height > 0 && !bitmap.is_empty() {
                let origin_x = pen_x + metrics.xmin as f32;
                let origin_y = baseline - (metrics.ymin + metrics.height as i32) as f32;
                let ix = origin_x.round() as i32;
                let iy = origin_y.round() as i32;
                for row in 0..metrics.height {
                    for col in 0..metrics.width {
                        let coverage = bitmap[row * metrics.width + col];
                        if coverage == 0 {
                            continue;
                        }
                        let px = ix + col as i32;
                        let py = iy + row as i32;
                        canvas.blend_alpha(px, py, color, coverage);
                        if bold {
                            canvas.blend_alpha(px + 1, py, color, coverage / 2);
                        }
                    }
                }
            }
            pen_x += metrics.advance_width;
        }
    }

    fn draw_cursor(&self, canvas: &mut Canvas, snapshot: &Snapshot) {
        if !snapshot.cursor_visible || !snapshot.cursor_viewport_has_value {
            return;
        }
        if snapshot.cursor_style == 1 {
            // Block cursor was inverted in draw_cell.
            return;
        }
        let (x, y, w, h) =
            self.cell_rect(i32::from(snapshot.cursor_x), i32::from(snapshot.cursor_y));
        match snapshot.cursor_style {
            0 => canvas.fill_rect(x, y, 2.min(w), h, snapshot.cursor_color),
            2 => canvas.fill_rect(x, y + h as i32 - 2, w, 2.min(h), snapshot.cursor_color),
            3 => {
                let color = snapshot.cursor_color;
                canvas.fill_rect(x, y, w, 1, color);
                canvas.fill_rect(x, y + h as i32 - 1, w, 1, color);
                canvas.fill_rect(x, y, 1, h, color);
                canvas.fill_rect(x + w as i32 - 1, y, 1, h, color);
            }
            _ => {}
        }
    }

    fn draw_images(
        &self,
        canvas: &mut Canvas,
        snapshot: &Snapshot,
        layer_filter: impl Fn(i32) -> bool,
    ) {
        let mut ordered: Vec<&Placement> = snapshot
            .placements
            .iter()
            .filter(|placement| placement.protocol == 0 && layer_filter(placement.layer))
            .collect();
        ordered.sort_by_key(|placement| (placement.layer, placement.z));
        for placement in ordered {
            let Some(image) = snapshot.image_data(placement.image_index) else {
                continue;
            };
            let Some(rgba) = image_to_rgba(image) else {
                continue;
            };
            let dst_x =
                placement.viewport_col * self.cell_width as i32 + placement.cell_offset_x as i32;
            let dst_y =
                placement.viewport_row * self.cell_height as i32 + placement.cell_offset_y as i32;
            let dst_w = placement.pixel_width.max(1);
            let dst_h = placement.pixel_height.max(1);
            let src_x = placement.source_x;
            let src_y = placement.source_y;
            let src_w = placement.source_width.max(1);
            let src_h = placement.source_height.max(1);
            canvas.draw_image(
                dst_x,
                dst_y,
                dst_w,
                dst_h,
                &rgba,
                image.width,
                image.height,
                src_x,
                src_y,
                src_w,
                src_h,
            );
        }
    }
}

fn cell_at(snapshot: &Snapshot, x: u16, y: u16) -> Option<&Cell> {
    let index = usize::from(y) * usize::from(snapshot.cols) + usize::from(x);
    snapshot.cells.get(index)
}

fn effective_colors(cell: &Cell, _default_bg: Rgb, _default_fg: Rgb) -> (Rgb, Rgb) {
    let mut fg = cell.fg;
    let mut bg = cell.bg;
    if cell.flags & STYLE_INVERSE != 0 {
        std::mem::swap(&mut fg, &mut bg);
    }
    (fg, bg)
}

fn blend_color(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    let mix = |x: u8, y: u8| -> u8 {
        let value = f32::from(x) * (1.0 - amount) + f32::from(y) * amount;
        value.round().clamp(0.0, 255.0) as u8
    };
    Rgb {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
    }
}

fn image_to_rgba(image: &ImageData) -> Option<Vec<u8>> {
    let pixels = image.width as usize * image.height as usize;
    let data = &image.pixels;
    match image.format {
        0 => {
            // RGB
            if data.len() < pixels * 3 {
                return None;
            }
            let mut rgba = Vec::with_capacity(pixels * 4);
            for chunk in data[..pixels * 3].as_chunks::<3>().0 {
                rgba.extend_from_slice(chunk);
                rgba.push(255);
            }
            Some(rgba)
        }
        1 => {
            // RGBA
            if data.len() < pixels * 4 {
                return None;
            }
            Some(data[..pixels * 4].to_vec())
        }
        3 => {
            // Grayscale + alpha
            if data.len() < pixels * 2 {
                return None;
            }
            let mut rgba = Vec::with_capacity(pixels * 4);
            for chunk in data[..pixels * 2].as_chunks::<2>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            Some(rgba)
        }
        4 => {
            // Grayscale
            if data.len() < pixels {
                return None;
            }
            let mut rgba = Vec::with_capacity(pixels * 4);
            for &value in &data[..pixels] {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
            Some(rgba)
        }
        _ => None,
    }
}

struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(width: u32, height: u32, background: Rgb) -> Self {
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..width as usize * height as usize {
            pixels.extend_from_slice(&[background.r, background.g, background.b, 255]);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: Rgb) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let index = ((y as usize) * self.width as usize + x as usize) * 4;
        self.pixels[index] = color.r;
        self.pixels[index + 1] = color.g;
        self.pixels[index + 2] = color.b;
        self.pixels[index + 3] = 255;
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: Rgb, alpha: u8) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || alpha == 0 {
            return;
        }
        let index = ((y as usize) * self.width as usize + x as usize) * 4;
        let a = f32::from(alpha) / 255.0;
        let blend = |dst: u8, src: u8| -> u8 {
            (f32::from(dst) * (1.0 - a) + f32::from(src) * a)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        self.pixels[index] = blend(self.pixels[index], color.r);
        self.pixels[index + 1] = blend(self.pixels[index + 1], color.g);
        self.pixels[index + 2] = blend(self.pixels[index + 2], color.b);
        self.pixels[index + 3] = 255;
    }

    fn blend_alpha(&mut self, x: i32, y: i32, color: Rgb, coverage: u8) {
        self.blend_pixel(x, y, color, coverage);
    }

    fn fill_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Rgb) {
        for py in y..y + height as i32 {
            for px in x..x + width as i32 {
                self.set_pixel(px, py, color);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_image(
        &mut self,
        dst_x: i32,
        dst_y: i32,
        dst_w: u32,
        dst_h: u32,
        rgba: &[u8],
        img_w: u32,
        img_h: u32,
        src_x: u32,
        src_y: u32,
        src_w: u32,
        src_h: u32,
    ) {
        if img_w == 0 || img_h == 0 || dst_w == 0 || dst_h == 0 {
            return;
        }
        let src_x = src_x.min(img_w);
        let src_y = src_y.min(img_h);
        let src_w = src_w.min(img_w.saturating_sub(src_x)).max(1);
        let src_h = src_h.min(img_h.saturating_sub(src_y)).max(1);
        let scale_x = src_w as f64 / dst_w as f64;
        let scale_y = src_h as f64 / dst_h as f64;
        for dy in 0..dst_h {
            let py = dst_y + dy as i32;
            if py < 0 || py >= self.height as i32 {
                continue;
            }
            let fy = src_y as f64 + (dy as f64 + 0.5) * scale_y - 0.5;
            for dx in 0..dst_w {
                let px = dst_x + dx as i32;
                if px < 0 || px >= self.width as i32 {
                    continue;
                }
                let fx = src_x as f64 + (dx as f64 + 0.5) * scale_x - 0.5;
                let (r, g, b, a) = sample_bilinear(rgba, img_w, img_h, fx, fy);
                if a == 0 {
                    continue;
                }
                self.blend_pixel(px, py, Rgb { r, g, b }, a);
            }
        }
    }
}

fn sample_bilinear(rgba: &[u8], width: u32, height: u32, x: f64, y: f64) -> (u8, u8, u8, u8) {
    let max_x = width.saturating_sub(1) as i32;
    let max_y = height.saturating_sub(1) as i32;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = x - x0 as f64;
    let ty = y - y0 as f64;
    let x1 = (x0 + 1).clamp(0, max_x);
    let y1 = (y0 + 1).clamp(0, max_y);
    let x0 = x0.clamp(0, max_x);
    let y0 = y0.clamp(0, max_y);
    let sample = |sx: u32, sy: u32| -> (f64, f64, f64, f64) {
        let index = ((sy as usize) * width as usize + sx as usize) * 4;
        (
            f64::from(rgba[index]),
            f64::from(rgba[index + 1]),
            f64::from(rgba[index + 2]),
            f64::from(rgba[index + 3]),
        )
    };
    let p00 = sample(x0 as u32, y0 as u32);
    let p10 = sample(x1 as u32, y0 as u32);
    let p01 = sample(x0 as u32, y1 as u32);
    let p11 = sample(x1 as u32, y1 as u32);
    let mix = |a: f64, b: f64, c: f64, d: f64| -> f64 {
        let top = a * (1.0 - tx) + b * tx;
        let bottom = c * (1.0 - tx) + d * tx;
        top * (1.0 - ty) + bottom * ty
    };
    let r = mix(p00.0, p10.0, p01.0, p11.0).round().clamp(0.0, 255.0) as u8;
    let g = mix(p00.1, p10.1, p01.1, p11.1).round().clamp(0.0, 255.0) as u8;
    let b = mix(p00.2, p10.2, p01.2, p11.2).round().clamp(0.0, 255.0) as u8;
    let a = mix(p00.3, p10.3, p01.3, p11.3).round().clamp(0.0, 255.0) as u8;
    (r, g, b, a)
}

/// Write an RGBA image to a PNG file.
pub fn write_png(path: &std::path::Path, image: &RgbaImage) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path)?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut encoder = encoder
        .write_header()
        .map_err(|error| Error::Png(error.to_string()))?;
    encoder
        .write_image_data(&image.pixels)
        .map_err(|error| Error::Png(error.to_string()))?;
    Ok(())
}

/// Extract the plain viewport text from a snapshot (helper for assertions).
pub fn snapshot_text(snapshot: &Snapshot) -> String {
    snapshot.text()
}

/// Compatibility helper for callers that want the public cell slice.
pub fn snapshot_cells(snapshot: &Snapshot) -> &[Cell] {
    &snapshot.cells
}

/// Compatibility helper for callers that want the public placement slice.
pub fn snapshot_placements(snapshot: &Snapshot) -> &[Placement] {
    &snapshot.placements
}
