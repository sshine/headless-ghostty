---
name: headless-ghostty
description: >-
  Render and validate terminal screenshots that need full Ghostty support, especially Kitty graphics/image previews and Unicode placeholders. Use when asked for a Ghostty screenshot, when testing inline terminal images, or when tmux/VHS capture loses images; prefer libghostty-vt/headless-ghostty and inspect the resulting PNG.
---

# headless-ghostty

tmux and VHS do not implement Ghostty's Kitty graphics protocol: a preview that
works in Ghostty shows up in their captures as blank cells or literal
`U+10EEEE` placeholders. Use a Ghostty VT backend instead of weakening the
test.

## Pick the backend

1. **`headless-ghostty` CLI.** Check `command -v headless-ghostty`, or run
   it straight from its flake with
   `nix run github:sshine/headless-ghostty -- ...`. It runs the child on a
   PTY, feeds the byte stream through `libghostty-vt` with Kitty image storage
   enabled, and writes a deterministic PNG plus JSON snapshot (cells, cursor,
   text and image placements). Typical invocation:
   `headless-ghostty --output shot.png --json shot.json --step 'wait:ready' --step 'send:hello\r' --step 'sleep:1' --assert-text 'hello' -- ./app`.
   Steps are `wait:REGEX`, `wait-image:N`, `send:TEXT`, `key:NAME`,
   `sleep:SECONDS`, `click:COL,ROW`; see its repository examples.
2. **`libghostty-vt` directly, for a project harness.** nixpkgs already
   provides `libghostty-vt` (with `out` and `dev` outputs) on Linux and macOS.
   Its C API includes the terminal parser, cell/render state, and Kitty
   graphics storage, Unicode-placeholder image list, and decoded pixels. See
   [references/libghostty-vt.md](references/libghostty-vt.md) for the headers,
   required setup and the expected CLI contract.
3. **A private real Ghostty window, only as a fallback.** When neither
   headless option is installed and the user accepts a temporary macOS window,
   run [scripts/ghostty-window-shot](scripts/ghostty-window-shot). It launches
   a uniquely titled new Ghostty instance with `--initial-command`, captures
   that window by CGWindowID with `screencapture -l`, and kills only the new
   instance. Never activate or close the user's existing Ghostty windows.
   This is a visual oracle, not a headless test.

Do not use tmux `capture-pane` or VHS as evidence for image rendering. They
are fine for text-only assertions; they cannot show Kitty graphics.

## Capture loop

- Isolate XDG config/data/state/runtime directories and use the project's
  deterministic mock provider or fixture where one exists.
- Drive the TUI through a PTY or the real Ghostty launch script; wait for a
  sentinel visible in the text snapshot instead of guessing with long sleeps.
- Render at the project's required sizes, then **open every output PNG with
  the image reading tool** and check the image itself: dimensions, aspect
  ratio, clipping, captions, placeholder rows and surrounding UI.
- Also assert machine-readable facts when the backend exposes them: text
  cells, image id/placement rectangle, placeholder row/column, image pixel
  dimensions and that the image pixels decode to the expected non-empty
  content. A screenshot you did not inspect is not evidence.
- Clean up the PTY process, temporary XDG root, output JSON and any private
  Ghostty instance. Leave no capture servers behind.

## This project's image-preview checks

For intron's Kitty previews, useful checks are:

- an inline preview from `,(image/preview! "docs/screenshot-chat.png")` or
  `/image docs/screenshot-chat.png` renders the image above its caption;
- a pasted bitmap (`^V`) renders with the `pasted image` caption;
- clicking the preview opens the enlarged modal viewer with its close hint;
- `INTRON_IMAGE_PROTOCOL=none` leaves Markdown image source as prose and makes
  `/image` explain the requirement.

If a headless backend cannot be built yet, state that clearly and pair the
protocol-level tests with one inspected real-Ghostty capture rather than
claiming tmux showed the image.
