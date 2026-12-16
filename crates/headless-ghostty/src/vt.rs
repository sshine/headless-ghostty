//! Safe Rust wrapper around the `libghostty-vt` C shim.

use std::ffi::c_void;
use std::io::{Cursor, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use crate::error::{Error, Result};

#[repr(C)]
struct HgTerminalRaw {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[repr(C)]
struct HgSysImage {
    width: u32,
    height: u32,
    data: *mut u8,
    data_len: usize,
}

#[repr(C)]
struct HgCellRaw {
    col: u16,
    flags: u16,
    underline: u8,
    text_len: u8,
    text: [u8; 64],
    fg_r: u8,
    fg_g: u8,
    fg_b: u8,
    bg_r: u8,
    bg_g: u8,
    bg_b: u8,
}

#[repr(C)]
struct HgImagePlacementRaw {
    viewport_col: i32,
    viewport_row: i32,
    grid_cols: u32,
    grid_rows: u32,
    cell_offset_x: u32,
    cell_offset_y: u32,
    pixel_width: u32,
    pixel_height: u32,
    source_x: u32,
    source_y: u32,
    source_width: u32,
    source_height: u32,
    image_id: u32,
    placement_id: u32,
    z: i32,
    layer: i32,
    protocol: i32,
    kitty_kind: i32,
    image_generation: u64,
    image_index: u32,
}

#[repr(C)]
struct HgImageRaw {
    image_id: u32,
    width: u32,
    height: u32,
    format: u32,
    generation: u64,
    pixels: *mut u8,
    pixels_len: usize,
}

#[repr(C)]
struct HgSnapshotRaw {
    cols: u16,
    rows: u16,
    background: Rgb,
    foreground: Rgb,
    cells: *mut HgCellRaw,
    cell_count: usize,
    image_count: usize,
    images: *mut HgImagePlacementRaw,
    image_data_count: usize,
    image_data: *mut HgImageRaw,
    cursor_visible: bool,
    cursor_viewport_has_value: bool,
    cursor_x: u16,
    cursor_y: u16,
    cursor_style: i32,
    cursor_r: u8,
    cursor_g: u8,
    cursor_b: u8,
    dirty: u32,
    placements_generation: u64,
}

type DecodePngFn =
    extern "C" fn(*mut c_void, *const c_void, *const u8, usize, *mut HgSysImage) -> bool;
type WritePtyFn = extern "C" fn(*mut c_void, *const u8, usize);

unsafe extern "C" {
    fn hg_terminal_new(
        cols: u16,
        rows: u16,
        cell_width: u32,
        cell_height: u32,
        bg_r: u8,
        bg_g: u8,
        bg_b: u8,
        fg_r: u8,
        fg_g: u8,
        fg_b: u8,
        storage_limit: usize,
    ) -> *mut HgTerminalRaw;
    fn hg_terminal_free(terminal: *mut HgTerminalRaw);
    fn hg_terminal_resize(
        terminal: *mut HgTerminalRaw,
        cols: u16,
        rows: u16,
        cell_width: u32,
        cell_height: u32,
    );
    fn hg_terminal_write(terminal: *mut HgTerminalRaw, data: *const u8, len: usize);
    fn hg_terminal_set_write_pty(
        terminal: *mut HgTerminalRaw,
        callback: Option<WritePtyFn>,
        userdata: *mut c_void,
    );
    fn hg_install_png_decoder(callback: Option<DecodePngFn>, userdata: *mut c_void);
    fn hg_alloc_pixels(allocator: *const c_void, len: usize) -> *mut u8;
    fn hg_terminal_snapshot(terminal: *mut HgTerminalRaw) -> *mut HgSnapshotRaw;
    fn hg_snapshot_free(snapshot: *mut HgSnapshotRaw);
}

/// One cell captured from the render state.
#[derive(Debug, Clone, Default)]
pub struct Cell {
    pub col: u16,
    pub flags: u16,
    pub underline: u8,
    pub text: String,
    pub fg: Rgb,
    pub bg: Rgb,
}

pub const STYLE_BOLD: u16 = 1 << 0;
pub const STYLE_ITALIC: u16 = 1 << 1;
pub const STYLE_FAINT: u16 = 1 << 2;
pub const STYLE_BLINK: u16 = 1 << 3;
pub const STYLE_INVERSE: u16 = 1 << 4;
pub const STYLE_INVISIBLE: u16 = 1 << 5;
pub const STYLE_STRIKETHROUGH: u16 = 1 << 6;
pub const STYLE_OVERLINE: u16 = 1 << 7;

/// One image placement on screen.
#[derive(Debug, Clone)]
pub struct Placement {
    pub viewport_col: i32,
    pub viewport_row: i32,
    pub grid_cols: u32,
    pub grid_rows: u32,
    pub cell_offset_x: u32,
    pub cell_offset_y: u32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub source_x: u32,
    pub source_y: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub image_id: u32,
    pub placement_id: u32,
    pub z: i32,
    pub layer: i32,
    pub protocol: i32,
    pub kitty_kind: i32,
    pub image_generation: u64,
    pub image_index: u32,
}

/// Decoded pixels stored in the Kitty graphics storage.
#[derive(Debug, Clone)]
pub struct ImageData {
    pub image_id: u32,
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub generation: u64,
    pub pixels: Vec<u8>,
}

/// One captured frame.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub cols: u16,
    pub rows: u16,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cells: Vec<Cell>,
    pub cell_count: usize,
    pub placements: Vec<Placement>,
    pub images: Vec<ImageData>,
    pub cursor_visible: bool,
    pub cursor_viewport_has_value: bool,
    pub cursor_x: u16,
    pub cursor_y: u16,
    pub cursor_style: i32,
    pub cursor_color: Rgb,
    pub dirty: u32,
    pub placements_generation: u64,
}

impl Snapshot {
    /// Plain text of the viewport, one trimmed line per row. Placeholder
    /// graphemes (U+10EEEE) become spaces so captions and surrounding text
    /// stay aligned.
    pub fn text(&self) -> String {
        let mut out = Vec::with_capacity(self.rows as usize);
        for y in 0..self.rows {
            let mut line = String::new();
            for x in 0..self.cols {
                let index = usize::from(y) * usize::from(self.cols) + usize::from(x);
                let cell = self.cells.get(index);
                match cell {
                    Some(cell) if !cell.text.is_empty() && !cell.text.contains('\u{10EEEE}') => {
                        line.push_str(&cell.text);
                    }
                    _ => line.push(' '),
                }
            }
            out.push(line.trim_end().to_string());
        }
        out.join("\n")
    }

    /// Number of unique Kitty image ids currently on screen.
    pub fn unique_image_count(&self) -> usize {
        let mut ids: Vec<u32> = self
            .placements
            .iter()
            .filter(|placement| placement.protocol == 0)
            .map(|placement| placement.image_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    }

    pub fn image_data(&self, image_index: u32) -> Option<&ImageData> {
        self.images.get(image_index as usize)
    }
}

struct WritePtyCtx {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

/// Owned libghostty-vt terminal and render state.
pub struct VtTerminal {
    raw: *mut HgTerminalRaw,
    _write_ctx: Box<WritePtyCtx>,
}

impl VtTerminal {
    pub fn new(
        cols: u16,
        rows: u16,
        cell_width: u32,
        cell_height: u32,
        background: Rgb,
        foreground: Rgb,
        writer: Arc<Mutex<Box<dyn Write + Send>>>,
    ) -> Result<Self> {
        install_png_decoder();
        let mut write_ctx = Box::new(WritePtyCtx { writer });
        let raw = unsafe {
            hg_terminal_new(
                cols,
                rows,
                cell_width,
                cell_height,
                background.r,
                background.g,
                background.b,
                foreground.r,
                foreground.g,
                foreground.b,
                64 * 1024 * 1024,
            )
        };
        if raw.is_null() {
            return Err(Error::Other(
                "failed to create libghostty-vt terminal".to_string(),
            ));
        }
        unsafe {
            hg_terminal_set_write_pty(
                raw,
                Some(write_pty_callback),
                (&mut *write_ctx as *mut WritePtyCtx).cast(),
            );
        }
        Ok(Self {
            raw,
            _write_ctx: write_ctx,
        })
    }

    pub fn write(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        unsafe {
            hg_terminal_write(self.raw, data.as_ptr(), data.len());
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16, cell_width: u32, cell_height: u32) {
        unsafe {
            hg_terminal_resize(self.raw, cols, rows, cell_width, cell_height);
        }
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        let raw = unsafe { hg_terminal_snapshot(self.raw) };
        if raw.is_null() {
            return Err(Error::Other(
                "failed to capture libghostty-vt snapshot".to_string(),
            ));
        }
        let result = unsafe { copy_snapshot(raw) };
        unsafe { hg_snapshot_free(raw) };
        Ok(result)
    }
}

impl Drop for VtTerminal {
    fn drop(&mut self) {
        unsafe {
            hg_terminal_free(self.raw);
        }
    }
}

unsafe fn copy_snapshot(raw: *mut HgSnapshotRaw) -> Snapshot {
    let raw = unsafe { &*raw };
    let cells = if raw.cells.is_null() || raw.cell_count == 0 {
        Vec::new()
    } else {
        let slice = unsafe { std::slice::from_raw_parts(raw.cells, raw.cell_count) };
        slice
            .iter()
            .map(|cell| {
                let len = usize::from(cell.text_len).min(cell.text.len());
                let bytes = &cell.text[..len];
                Cell {
                    col: cell.col,
                    flags: cell.flags,
                    underline: cell.underline,
                    text: String::from_utf8_lossy(bytes).into_owned(),
                    fg: Rgb {
                        r: cell.fg_r,
                        g: cell.fg_g,
                        b: cell.fg_b,
                    },
                    bg: Rgb {
                        r: cell.bg_r,
                        g: cell.bg_g,
                        b: cell.bg_b,
                    },
                }
            })
            .collect()
    };
    let placements = if raw.images.is_null() || raw.image_count == 0 {
        Vec::new()
    } else {
        let slice = unsafe { std::slice::from_raw_parts(raw.images, raw.image_count) };
        slice
            .iter()
            .map(|p| Placement {
                viewport_col: p.viewport_col,
                viewport_row: p.viewport_row,
                grid_cols: p.grid_cols,
                grid_rows: p.grid_rows,
                cell_offset_x: p.cell_offset_x,
                cell_offset_y: p.cell_offset_y,
                pixel_width: p.pixel_width,
                pixel_height: p.pixel_height,
                source_x: p.source_x,
                source_y: p.source_y,
                source_width: p.source_width,
                source_height: p.source_height,
                image_id: p.image_id,
                placement_id: p.placement_id,
                z: p.z,
                layer: p.layer,
                protocol: p.protocol,
                kitty_kind: p.kitty_kind,
                image_generation: p.image_generation,
                image_index: p.image_index,
            })
            .collect()
    };
    let images = if raw.image_data.is_null() || raw.image_data_count == 0 {
        Vec::new()
    } else {
        let slice = unsafe { std::slice::from_raw_parts(raw.image_data, raw.image_data_count) };
        slice
            .iter()
            .map(|image| {
                let pixels = if image.pixels.is_null() || image.pixels_len == 0 {
                    Vec::new()
                } else {
                    unsafe { std::slice::from_raw_parts(image.pixels, image.pixels_len) }.to_vec()
                };
                ImageData {
                    image_id: image.image_id,
                    width: image.width,
                    height: image.height,
                    format: image.format,
                    generation: image.generation,
                    pixels,
                }
            })
            .collect()
    };
    Snapshot {
        cols: raw.cols,
        rows: raw.rows,
        background: raw.background,
        foreground: raw.foreground,
        cells,
        cell_count: raw.cell_count,
        placements,
        images,
        cursor_visible: raw.cursor_visible,
        cursor_viewport_has_value: raw.cursor_viewport_has_value,
        cursor_x: raw.cursor_x,
        cursor_y: raw.cursor_y,
        cursor_style: raw.cursor_style,
        cursor_color: Rgb {
            r: raw.cursor_r,
            g: raw.cursor_g,
            b: raw.cursor_b,
        },
        dirty: raw.dirty,
        placements_generation: raw.placements_generation,
    }
}

extern "C" fn write_pty_callback(userdata: *mut c_void, data: *const u8, len: usize) {
    if userdata.is_null() || data.is_null() || len == 0 {
        return;
    }
    let ctx = unsafe { &*(userdata as *const WritePtyCtx) };
    if let Ok(mut writer) = ctx.writer.lock() {
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        let _ = writer.write_all(bytes);
        let _ = writer.flush();
    }
}

extern "C" fn decode_png_callback(
    _userdata: *mut c_void,
    allocator: *const c_void,
    data: *const u8,
    data_len: usize,
    out: *mut HgSysImage,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        decode_png_inner(allocator, data, data_len, out)
    }))
    .unwrap_or(false)
}

fn decode_png_inner(
    allocator: *const c_void,
    data: *const u8,
    data_len: usize,
    out: *mut HgSysImage,
) -> bool {
    if data.is_null() || out.is_null() || data_len == 0 {
        return false;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, data_len) };
    let Ok((width, height, rgba)) = decode_png_rgba(bytes) else {
        return false;
    };
    let len = rgba.len();
    let ptr = unsafe { hg_alloc_pixels(allocator, len) };
    if ptr.is_null() {
        return false;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), ptr, len);
        (*out).width = width;
        (*out).height = height;
        (*out).data = ptr;
        (*out).data_len = len;
    }
    true
}

fn decode_png_rgba(bytes: &[u8]) -> std::result::Result<(u32, u32, Vec<u8>), String> {
    let cursor = Cursor::new(bytes);
    let mut decoder = png::Decoder::new(cursor);
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::ALPHA | png::Transformations::STRIP_16,
    );
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("PNG header: {error}"))?;
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| "PNG dimensions overflow".to_string())?;
    let mut buffer = vec![0u8; buffer_size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("PNG frame: {error}"))?;
    let data = &buffer[..info.buffer_size()];
    let width = info.width;
    let height = info.height;
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "PNG dimensions overflow".to_string())?;
    let mut rgba = Vec::with_capacity(pixels * 4);
    match info.color_type {
        png::ColorType::Rgba => {
            if data.len() < pixels * 4 {
                return Err("short RGBA PNG".to_string());
            }
            rgba.extend_from_slice(&data[..pixels * 4]);
        }
        png::ColorType::Rgb => {
            if data.len() < pixels * 3 {
                return Err("short RGB PNG".to_string());
            }
            for chunk in data[..pixels * 3].as_chunks::<3>().0 {
                rgba.extend_from_slice(chunk);
                rgba.push(255);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if data.len() < pixels * 2 {
                return Err("short grayscale-alpha PNG".to_string());
            }
            for chunk in data[..pixels * 2].as_chunks::<2>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
        }
        png::ColorType::Grayscale => {
            if data.len() < pixels {
                return Err("short grayscale PNG".to_string());
            }
            for &value in &data[..pixels] {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        other => return Err(format!("unsupported PNG colour type {other:?}")),
    }
    Ok((width, height, rgba))
}

fn install_png_decoder() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        hg_install_png_decoder(Some(decode_png_callback), std::ptr::null_mut());
    });
}
