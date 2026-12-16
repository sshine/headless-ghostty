# headless-ghostty

Headless Ghostty VT terminal runner and screenshot tool.

{{readme}}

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
