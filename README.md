# headless-ghostty

Headless Ghostty VT terminal runner and screenshot tool.

## headless-ghostty

Run a terminal program on a PTY, feed its bytes through Ghostty's VT
engine (`libghostty-vt`) and capture a PNG screenshot or JSON snapshot.

`headless-ghostty` exists because tmux and VHS do not implement Ghostty's
Kitty graphics protocol. Its VT engine decodes Kitty images, resolves
Unicode placeholder cells (`U+10EEEE`) and returns the render-state image
list, so terminal image previews appear in captured screenshots.

### Installation

Run it directly from the flake:

```
$ nix run github:sshine/headless-ghostty -- --help
```

Or add it as a flake input and use the package/overlay like any other Nix
package. The source build links a static `libghostty-vt` from nixpkgs; the
release tarballs are self-contained per platform and pinned by
`nix/binary.nix`.

### Usage

```
$ headless-ghostty --output shot.png --json shot.json \
    --step 'wait:ready' --step 'send:hello\r' --step 'sleep:1' -- ./my-tui
```

Scripted steps run in order:

- `wait:REGEX` waits until the viewport text matches a regex.
- `wait-image:N` waits for at least N unique Kitty images on screen.
- `send:TEXT` sends text (supports `\r`, `\n`, `\t`, `\e`, `\xNN`).
- `key:NAME` sends a named key (`Enter`, `Esc`, `Tab`, `Up`, `Ctrl-C`, ...).
- `sleep:SECONDS` waits while still consuming child output.
- `click:COL,ROW` sends a 1-based SGR mouse click.

Add `--assert-text REGEX` or `--assert-image-count N` to turn the capture
into a regression check. The JSON snapshot records viewport text, cursor
state and every image placement (id, layer, grid rectangle and source rect).

### Terminal support

The child sees `TERM=xterm-ghostty`, `TERM_PROGRAM=ghostty` and truecolor,
so applications take their Ghostty code paths. Kitty images are limited to
64 MiB of storage; PNG payloads are decoded through the Rust `png` crate
installed in `ghostty_sys_set`.

## Closed-loop example

`examples/intron-image-preview.sh` drives intron with its deterministic mock
provider, runs `,(image/preview! "docs/screenshot-chat.png")` through the comma
REPL, captures the inline Kitty image preview, then clicks the preview to open
the enlarged modal viewer:

```sh
nix run . -- --version
examples/intron-image-preview.sh \
  --headless "$(nix build . --no-link --print-out-paths)/bin/headless-ghostty" \
  --intron ~/Projects/nursery/intron --out /tmp/headless-ghostty-demo
```

![intron inline image preview captured by headless-ghostty](docs/intron-image-preview.png)

![intron enlarged image viewer captured by headless-ghostty](docs/intron-viewer.png)

## License

Licensed under either of Apache License, Version 2.0 or MIT license at your option.
