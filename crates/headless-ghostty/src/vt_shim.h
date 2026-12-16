#ifndef HG_VT_SHIM_H
#define HG_VT_SHIM_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define HG_GRAPHEME_MAX 64

typedef struct {
  uint8_t r, g, b;
} HgRgb;

typedef struct {
  uint32_t width;
  uint32_t height;
  uint8_t *data;
  size_t data_len;
} HgSysImage;

typedef bool (*HgDecodePngFn)(void *userdata,
                              const void *allocator,
                              const uint8_t *data,
                              size_t data_len,
                              HgSysImage *out);

typedef void (*HgWritePtyFn)(void *userdata, const uint8_t *data, size_t len);

typedef struct HgTerminal HgTerminal;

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
                            size_t storage_limit);
void hg_terminal_free(HgTerminal *terminal);
void hg_terminal_resize(HgTerminal *terminal,
                        uint16_t cols,
                        uint16_t rows,
                        uint32_t cell_width,
                        uint32_t cell_height);
void hg_terminal_write(HgTerminal *terminal, const uint8_t *data, size_t len);
void hg_terminal_set_write_pty(HgTerminal *terminal,
                               HgWritePtyFn callback,
                               void *userdata);

void hg_install_png_decoder(HgDecodePngFn callback, void *userdata);
uint8_t *hg_alloc_pixels(const void *allocator, size_t len);

typedef enum {
  HG_STYLE_BOLD = 1u << 0,
  HG_STYLE_ITALIC = 1u << 1,
  HG_STYLE_FAINT = 1u << 2,
  HG_STYLE_BLINK = 1u << 3,
  HG_STYLE_INVERSE = 1u << 4,
  HG_STYLE_INVISIBLE = 1u << 5,
  HG_STYLE_STRIKETHROUGH = 1u << 6,
  HG_STYLE_OVERLINE = 1u << 7,
} HgStyleFlags;

typedef struct {
  uint16_t col;
  uint16_t flags;
  uint8_t underline;
  uint8_t text_len;
  char text[HG_GRAPHEME_MAX];
  uint8_t fg_r, fg_g, fg_b;
  uint8_t bg_r, bg_g, bg_b;
} HgCell;

typedef struct {
  int32_t viewport_col;
  int32_t viewport_row;
  uint32_t grid_cols;
  uint32_t grid_rows;
  uint32_t cell_offset_x;
  uint32_t cell_offset_y;
  uint32_t pixel_width;
  uint32_t pixel_height;
  uint32_t source_x;
  uint32_t source_y;
  uint32_t source_width;
  uint32_t source_height;
  uint32_t image_id;
  uint32_t placement_id;
  int32_t z;
  int32_t layer;
  int32_t protocol;
  int32_t kitty_kind;
  uint64_t image_generation;
  uint32_t image_index;
} HgImagePlacement;

typedef struct {
  uint32_t image_id;
  uint32_t width;
  uint32_t height;
  uint32_t format;
  uint64_t generation;
  uint8_t *pixels;
  size_t pixels_len;
} HgImage;

typedef struct {
  uint16_t cols;
  uint16_t rows;
  HgRgb background;
  HgRgb foreground;
  HgCell *cells;
  size_t cell_count;
  size_t image_count;
  HgImagePlacement *images;
  size_t image_data_count;
  HgImage *image_data;
  bool cursor_visible;
  bool cursor_viewport_has_value;
  uint16_t cursor_x;
  uint16_t cursor_y;
  int32_t cursor_style;
  uint8_t cursor_r, cursor_g, cursor_b;
  uint32_t dirty;
  uint64_t placements_generation;
} HgSnapshot;

HgSnapshot *hg_terminal_snapshot(HgTerminal *terminal);
void hg_snapshot_free(HgSnapshot *snapshot);

#ifdef __cplusplus
}
#endif

#endif
