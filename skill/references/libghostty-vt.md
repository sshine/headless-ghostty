# Building on libghostty-vt

## What already exists

- Upstream Ghostty extracts its VT engine as `libghostty-vt` with a C API:
  `ghostty/vt.h` and headers under `ghostty/vt/`.
- nixpkgs already packages `libghostty-vt` on `aarch64-darwin`, `x86_64-linux`
  and `aarch64-linux` (at the time of writing, version
  `0.1.0-unstable-2026-08-06`). It has `out` and `dev` outputs and exports
  pkg-config modules `libghostty-vt` and `libghostty-vt-static`. It is a
  library only; it does **not** install a headless CLI.
- `include/ghostty/vt/kitty_graphics.h` documents image storage, pixel reading
  and placement inspection. `include/ghostty/vt/render.h` documents render
  state including an image list that resolves both cell placements and
  Unicode placeholders (`U+10EEEE`) into viewport rectangles, source rects,
  layers and z-order.
- `ghostty_terminal_set()` exposes
  `GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT`; PNG decoding is enabled
  through `ghostty_sys_set()` / `GHOSTTY_SYS_OPT_DECODE_PNG`, as shown in the
  upstream C example `c-vt-kitty-graphics/src/main.c`.
- Ghostty's GPU/application layer and font renderer are not part of the
  `libghostty-vt` package on macOS. A package must render the VT snapshot to
  PNG itself (cells + styles + font glyphs + image rectangles), or emit
  SVG/HTML and rasterize through a pinned browser.

## The `headless-ghostty` package

`github:sshine/headless-ghostty` is the working implementation. It links
nixpkgs' `libghostty-vt` through a small C shim, embeds JetBrains Mono Nerd
Font, and exposes the CLI:

```
headless-ghostty \
  --cols 120 --rows 40 --cell-width 10 --cell-height 20 \
  --cwd DIR --timeout 15 \
  --output out/preview.png --json out/preview.json \
  --step 'wait:Scripted' \
  --step 'send:,(image/preview! "docs/screenshot-chat.png")\r' \
  --step 'wait-image:1' --step 'sleep:0.5' \
  --step 'click:20,10' --step 'sleep:0.5' \
  --assert-text 'click or Esc to close' \
  --assert-image-count 2 \
  -- ./app --provider mock
```

The runner:

1. Spawns the child under a fresh PTY with the requested winsize (and pixel
   dimensions) and isolated environment.
2. Pipes output bytes into a `libghostty-vt` terminal created with a nonzero
   Kitty image storage limit and PNG decoding installed through
   `ghostty_sys_set`.
3. Applies scripted input (text, named keys and 1-based SGR mouse clicks) by
   writing to the PTY master, waiting on text regexes or image count, with a
   per-wait timeout.
4. Reads a render-state snapshot: cells, cursor, image list and decoded image
   pixels from `ghostty_kitty_graphics_image_get()`.
5. Renders a PNG (cells, backgrounds, styles, cursor and image list entries in
   layer/z order) and writes the JSON snapshot for headless assertions.
6. Exits nonzero on failed assertions and cleans up the child and PTY.

Its `examples/intron-image-preview.sh` is the closed-loop test against
intron's inline Kitty image preview and modal viewer. Keep new tests on the
same pattern: `--assert-text` plus `--assert-image-count`, and inspect the
PNG.

## Why not just use a window

A real Ghostty window is useful as a quick visual oracle and is what
[scripts/ghostty-window-shot](../scripts/ghostty-window-shot) does, but it
requires macOS screen-capture access, opens a visible window, depends on
window-server timing, and cannot assert cell/image state directly. The
libghostty-vt runner is deterministic and works on Linux too.
