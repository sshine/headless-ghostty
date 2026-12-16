#define _POSIX_C_SOURCE 200809L

#include "vt_shim.h"

#include <ghostty/vt.h>

#include <stdlib.h>
#include <string.h>

struct HgTerminal {
  GhosttyTerminal terminal;
  GhosttyRenderState render_state;
  GhosttyRenderStateRowIterator row_iter;
  GhosttyRenderStateRowCells cells;
  GhosttyRenderStateImageIterator image_iter;
  HgWritePtyFn write_cb;
  void *write_userdata;
};

static HgDecodePngFn g_decode_png = NULL;
static void *g_decode_userdata = NULL;

static bool decode_png_trampoline(void *userdata,
                                  const GhosttyAllocator *allocator,
                                  const uint8_t *data,
                                  size_t data_len,
                                  GhosttySysImage *out) {
  if (!g_decode_png || !out) return false;
  HgSysImage image;
  memset(&image, 0, sizeof(image));
  if (!g_decode_png(userdata ? userdata : g_decode_userdata, allocator, data,
                    data_len, &image)) {
    return false;
  }
  out->width = image.width;
  out->height = image.height;
  out->data = image.data;
  out->data_len = image.data_len;
  return true;
}

void hg_install_png_decoder(HgDecodePngFn callback, void *userdata) {
  g_decode_png = callback;
  g_decode_userdata = userdata;
  ghostty_sys_set(GHOSTTY_SYS_OPT_USERDATA, userdata);
  ghostty_sys_set(GHOSTTY_SYS_OPT_DECODE_PNG,
                  (const void *)decode_png_trampoline);
}

uint8_t *hg_alloc_pixels(const void *allocator, size_t len) {
  return ghostty_alloc((const GhosttyAllocator *)allocator, len);
}

static void write_pty_trampoline(GhosttyTerminal terminal,
                                 void *userdata,
                                 const uint8_t *data,
                                 size_t len) {
  (void)terminal;
  HgTerminal *t = (HgTerminal *)userdata;
  if (t && t->write_cb) {
    t->write_cb(t->write_userdata, data, len);
  }
}

static void free_terminal_fields(HgTerminal *t) {
  if (!t) return;
  if (t->row_iter) {
    ghostty_render_state_row_iterator_free(t->row_iter);
    t->row_iter = NULL;
  }
  if (t->cells) {
    ghostty_render_state_row_cells_free(t->cells);
    t->cells = NULL;
  }
  if (t->image_iter) {
    ghostty_render_state_image_iterator_free(t->image_iter);
    t->image_iter = NULL;
  }
  if (t->render_state) {
    ghostty_render_state_free(t->render_state);
    t->render_state = NULL;
  }
  if (t->terminal) {
    ghostty_terminal_free(t->terminal);
    t->terminal = NULL;
  }
}

HgTerminal *hg_terminal_new(uint16_t cols,
                            uint16_t rows,
                            uint32_t cell_width,
                            uint32_t cell_height,
                            uint8_t bg_r,
                            uint8_t bg_g,
                            uint8_t bg_b,
                            uint8_t fg_r,
                            uint8_t fg_g,
                            uint8_t fg_b,
                            size_t storage_limit) {
  HgTerminal *t = (HgTerminal *)calloc(1, sizeof(HgTerminal));
  if (!t) return NULL;
  if (ghostty_terminal_new(NULL, &t->terminal, cols, rows) != GHOSTTY_SUCCESS) {
    free(t);
    return NULL;
  }
  ghostty_terminal_resize(t->terminal, cols, rows, cell_width, cell_height);
  if (storage_limit > 0) {
    uint64_t limit = (uint64_t)storage_limit;
    ghostty_terminal_set(t->terminal,
                         GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT, &limit);
  }
  GhosttyColorRgb bg = {bg_r, bg_g, bg_b};
  GhosttyColorRgb fg = {fg_r, fg_g, fg_b};
  ghostty_terminal_set(t->terminal, GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, &bg);
  ghostty_terminal_set(t->terminal, GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, &fg);
  ghostty_terminal_set(t->terminal, GHOSTTY_TERMINAL_OPT_USERDATA, t);
  ghostty_terminal_set(t->terminal, GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                       (const void *)write_pty_trampoline);

  if (ghostty_render_state_new(NULL, &t->render_state) != GHOSTTY_SUCCESS ||
      ghostty_render_state_row_iterator_new(NULL, &t->row_iter) !=
          GHOSTTY_SUCCESS ||
      ghostty_render_state_row_cells_new(NULL, &t->cells) != GHOSTTY_SUCCESS ||
      ghostty_render_state_image_iterator_new(NULL, &t->image_iter) !=
          GHOSTTY_SUCCESS) {
    free_terminal_fields(t);
    free(t);
    return NULL;
  }
  return t;
}

void hg_terminal_free(HgTerminal *terminal) {
  if (!terminal) return;
  free_terminal_fields(terminal);
  free(terminal);
}

void hg_terminal_resize(HgTerminal *terminal,
                        uint16_t cols,
                        uint16_t rows,
                        uint32_t cell_width,
                        uint32_t cell_height) {
  if (!terminal) return;
  ghostty_terminal_resize(terminal->terminal, cols, rows, cell_width,
                          cell_height);
}

void hg_terminal_write(HgTerminal *terminal, const uint8_t *data, size_t len) {
  if (!terminal || !data || len == 0) return;
  ghostty_terminal_vt_write(terminal->terminal, data, len);
}

void hg_terminal_set_write_pty(HgTerminal *terminal,
                               HgWritePtyFn callback,
                               void *userdata) {
  if (!terminal) return;
  terminal->write_cb = callback;
  terminal->write_userdata = userdata;
}

static uint32_t find_or_add_image(HgSnapshot *snapshot,
                                  HgTerminal *terminal,
                                  uint32_t image_id,
                                  uint64_t generation) {
  for (size_t i = 0; i < snapshot->image_data_count; i++) {
    if (snapshot->image_data[i].image_id == image_id) {
      snapshot->image_data[i].generation = generation;
      return (uint32_t)i;
    }
  }
  GhosttyKittyGraphics graphics = NULL;
  if (ghostty_terminal_get(terminal->terminal,
                           GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS,
                           &graphics) != GHOSTTY_SUCCESS ||
      !graphics) {
    return UINT32_MAX;
  }
  GhosttyKittyGraphicsImage image = ghostty_kitty_graphics_image(graphics, image_id);
  if (!image) return UINT32_MAX;

  uint32_t width = 0, height = 0;
  GhosttyKittyImageFormat format = 0;
  GhosttyString pixels = {0};
  GhosttyKittyGraphicsImageData keys[4] = {
      GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_WIDTH,
      GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_HEIGHT,
      GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_FORMAT,
      GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_PIXELS,
  };
  void *values[4] = {&width, &height, &format, &pixels};
  if (ghostty_kitty_graphics_image_get_multi(image, 4, keys, values, NULL) !=
      GHOSTTY_SUCCESS) {
    return UINT32_MAX;
  }
  if (!pixels.ptr || pixels.len == 0) return UINT32_MAX;

  uint8_t *copy = (uint8_t *)malloc(pixels.len);
  if (!copy) return UINT32_MAX;
  memcpy(copy, pixels.ptr, pixels.len);

  size_t count = snapshot->image_data_count + 1;
  HgImage *grown = (HgImage *)realloc(snapshot->image_data,
                                      count * sizeof(HgImage));
  if (!grown) {
    free(copy);
    return UINT32_MAX;
  }
  snapshot->image_data = grown;
  HgImage *entry = &snapshot->image_data[snapshot->image_data_count];
  memset(entry, 0, sizeof(*entry));
  entry->image_id = image_id;
  entry->width = width;
  entry->height = height;
  entry->format = (uint32_t)format;
  entry->generation = generation;
  entry->pixels = copy;
  entry->pixels_len = pixels.len;
  snapshot->image_data_count = count;
  return (uint32_t)(count - 1);
}

HgSnapshot *hg_terminal_snapshot(HgTerminal *t) {
  if (!t) return NULL;
  if (ghostty_render_state_update(t->render_state, t->terminal) !=
      GHOSTTY_SUCCESS) {
    return NULL;
  }
  HgSnapshot *snapshot = (HgSnapshot *)calloc(1, sizeof(HgSnapshot));
  if (!snapshot) return NULL;

  uint16_t cols = 0, rows = 0;
  ghostty_render_state_get(t->render_state, GHOSTTY_RENDER_STATE_DATA_COLS, &cols);
  ghostty_render_state_get(t->render_state, GHOSTTY_RENDER_STATE_DATA_ROWS, &rows);
  snapshot->cols = cols;
  snapshot->rows = rows;

  GhosttyRenderStateColors colors = GHOSTTY_INIT_SIZED(GhosttyRenderStateColors);
  if (ghostty_render_state_get(t->render_state,
                               GHOSTTY_RENDER_STATE_DATA_COLORS,
                               &colors) == GHOSTTY_SUCCESS) {
    snapshot->background = (HgRgb){colors.background.r, colors.background.g,
                                   colors.background.b};
    snapshot->foreground = (HgRgb){colors.foreground.r, colors.foreground.g,
                                   colors.foreground.b};
  }
  GhosttyRenderStateCursor cursor =
      GHOSTTY_INIT_SIZED(GhosttyRenderStateCursor);
  if (ghostty_render_state_get(t->render_state,
                               GHOSTTY_RENDER_STATE_DATA_CURSOR,
                               &cursor) == GHOSTTY_SUCCESS) {
    snapshot->cursor_visible = cursor.visible;
    snapshot->cursor_viewport_has_value = cursor.viewport_has_value;
    snapshot->cursor_x = cursor.viewport_x;
    snapshot->cursor_y = cursor.viewport_y;
    snapshot->cursor_style = (int32_t)cursor.visual_style;
    if (colors.cursor_has_value) {
      snapshot->cursor_r = colors.cursor.r;
      snapshot->cursor_g = colors.cursor.g;
      snapshot->cursor_b = colors.cursor.b;
    } else {
      snapshot->cursor_r = colors.foreground.r;
      snapshot->cursor_g = colors.foreground.g;
      snapshot->cursor_b = colors.foreground.b;
    }
  }
  GhosttyRenderStateDirty dirty = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
  ghostty_render_state_get(t->render_state, GHOSTTY_RENDER_STATE_DATA_DIRTY, &dirty);
  snapshot->dirty = (uint32_t)dirty;
  uint64_t placements_generation = 0;
  ghostty_render_state_get(
      t->render_state,
      GHOSTTY_RENDER_STATE_DATA_IMAGE_PLACEMENTS_GENERATION,
      &placements_generation);
  snapshot->placements_generation = placements_generation;

  size_t cell_count = (size_t)cols * (size_t)rows;
  snapshot->cells = (HgCell *)calloc(cell_count, sizeof(HgCell));
  if (!snapshot->cells) {
    hg_snapshot_free(snapshot);
    return NULL;
  }
  snapshot->cell_count = cell_count;

  if (ghostty_render_state_get(t->render_state,
                               GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                               &t->row_iter) != GHOSTTY_SUCCESS) {
    hg_snapshot_free(snapshot);
    return NULL;
  }

  size_t next_row = 0;
  while (ghostty_render_state_row_iterator_next(t->row_iter)) {
    int32_t viewport_y = -1;
    if (ghostty_render_state_row_get(t->row_iter,
                                     GHOSTTY_RENDER_STATE_ROW_DATA_VIEWPORT_Y,
                                     &viewport_y) != GHOSTTY_SUCCESS) {
      viewport_y = (int32_t)next_row;
    }
    next_row++;
    if (viewport_y < 0 || viewport_y >= (int32_t)rows) continue;
    if (ghostty_render_state_row_get(t->row_iter,
                                     GHOSTTY_RENDER_STATE_ROW_DATA_CELLS,
                                     &t->cells) != GHOSTTY_SUCCESS) {
      continue;
    }
    for (uint16_t x = 0; x < cols; x++) {
      if (ghostty_render_state_row_cells_select(t->cells, x) != GHOSTTY_SUCCESS) {
        continue;
      }
      HgCell *cell = &snapshot->cells[(size_t)viewport_y * cols + x];
      cell->col = x;

      GhosttyStyle style;
      memset(&style, 0, sizeof(style));
      ghostty_render_state_row_cells_get(t->cells,
                                         GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE,
                                         &style);
      if (style.flags & GHOSTTY_STYLE_FLAG_BOLD) cell->flags |= HG_STYLE_BOLD;
      if (style.flags & GHOSTTY_STYLE_FLAG_ITALIC) cell->flags |= HG_STYLE_ITALIC;
      if (style.flags & GHOSTTY_STYLE_FLAG_FAINT) cell->flags |= HG_STYLE_FAINT;
      if (style.flags & GHOSTTY_STYLE_FLAG_BLINK) cell->flags |= HG_STYLE_BLINK;
      if (style.flags & GHOSTTY_STYLE_FLAG_INVERSE) cell->flags |= HG_STYLE_INVERSE;
      if (style.flags & GHOSTTY_STYLE_FLAG_INVISIBLE) cell->flags |= HG_STYLE_INVISIBLE;
      if (style.flags & GHOSTTY_STYLE_FLAG_STRIKETHROUGH)
        cell->flags |= HG_STYLE_STRIKETHROUGH;
      if (style.flags & GHOSTTY_STYLE_FLAG_OVERLINE)
        cell->flags |= HG_STYLE_OVERLINE;
      cell->underline = (uint8_t)GHOSTTY_STYLE_UNDERLINE(style);

      GhosttyColorRgb fg, bg;
      if (ghostty_render_state_row_cells_get(
              t->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR, &fg) !=
          GHOSTTY_SUCCESS) {
        fg = colors.foreground;
      }
      if (ghostty_render_state_row_cells_get(
              t->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR, &bg) !=
          GHOSTTY_SUCCESS) {
        bg = colors.background;
      }
      cell->fg_r = fg.r;
      cell->fg_g = fg.g;
      cell->fg_b = fg.b;
      cell->bg_r = bg.r;
      cell->bg_g = bg.g;
      cell->bg_b = bg.b;

      GhosttyBuffer buffer = {
          .ptr = (uint8_t *)cell->text,
          .cap = HG_GRAPHEME_MAX,
          .len = 0,
      };
      if (ghostty_render_state_row_cells_get(
              t->cells,
              GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8,
              &buffer) == GHOSTTY_SUCCESS) {
        cell->text_len = (uint8_t)(buffer.len <= HG_GRAPHEME_MAX
                                       ? buffer.len
                                       : HG_GRAPHEME_MAX);
      } else {
        cell->text_len = 0;
      }
    }
  }

  if (ghostty_render_state_get(t->render_state,
                               GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR,
                               &t->image_iter) == GHOSTTY_SUCCESS) {
    while (ghostty_render_state_image_iterator_next(t->image_iter)) {
      HgImagePlacement p;
      memset(&p, 0, sizeof(p));
      uint32_t protocol = 0, image_id = 0, grid_cols = 0, grid_rows = 0;
      uint32_t offset_x = 0, offset_y = 0, pixel_width = 0, pixel_height = 0;
      uint32_t src_x = 0, src_y = 0, src_w = 0, src_h = 0;
      uint32_t placement_id = 0;
      int32_t layer = 0, z = 0, col = 0, row = 0, kind = 0;
      uint64_t generation = 0;

      GhosttyRenderStateImageData keys[] = {
          GHOSTTY_RENDER_STATE_IMAGE_DATA_PROTOCOL,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_GENERATION,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_LAYER,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_Z,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_COLS,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_GRID_ROWS,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_X,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_Y,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_HEIGHT,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_X,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_Y,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_WIDTH,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_HEIGHT,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_PLACEMENT_ID,
          GHOSTTY_RENDER_STATE_IMAGE_DATA_KITTY_KIND,
      };
      void *values[] = {
          &protocol,       &image_id,   &generation,  &layer,
          &z,              &col,        &row,         &grid_cols,
          &grid_rows,      &offset_x,   &offset_y,    &pixel_width,
          &pixel_height,   &src_x,      &src_y,       &src_w,
          &src_h,          &placement_id, &kind,
      };
      if (ghostty_render_state_image_get_multi(
              t->image_iter,
              sizeof(keys) / sizeof(keys[0]),
              keys,
              values,
              NULL) != GHOSTTY_SUCCESS) {
        continue;
      }
      if (protocol != GHOSTTY_IMAGE_PROTOCOL_KITTY) continue;
      p.viewport_col = col;
      p.viewport_row = row;
      p.grid_cols = grid_cols;
      p.grid_rows = grid_rows;
      p.cell_offset_x = offset_x;
      p.cell_offset_y = offset_y;
      p.pixel_width = pixel_width;
      p.pixel_height = pixel_height;
      p.source_x = src_x;
      p.source_y = src_y;
      p.source_width = src_w;
      p.source_height = src_h;
      p.image_id = image_id;
      p.placement_id = placement_id;
      p.z = z;
      p.layer = layer;
      p.protocol = (int32_t)protocol;
      p.kitty_kind = kind;
      p.image_generation = generation;
      p.image_index = find_or_add_image(snapshot, t, image_id, generation);

      size_t count = snapshot->image_count + 1;
      HgImagePlacement *grown =
          (HgImagePlacement *)realloc(snapshot->images, count * sizeof(HgImagePlacement));
      if (!grown) continue;
      snapshot->images = grown;
      snapshot->images[snapshot->image_count] = p;
      snapshot->image_count = count;
    }
  }

  return snapshot;
}

void hg_snapshot_free(HgSnapshot *snapshot) {
  if (!snapshot) return;
  free(snapshot->cells);
  free(snapshot->images);
  if (snapshot->image_data) {
    for (size_t i = 0; i < snapshot->image_data_count; i++) {
      free(snapshot->image_data[i].pixels);
    }
    free(snapshot->image_data);
  }
  free(snapshot);
}
