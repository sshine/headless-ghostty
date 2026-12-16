# Default recipe: list available commands
default:
    @just --list

# Format all code (Rust + Nix + Markdown)
fmt:
    treefmt

# Check formatting (Rust + Nix + Markdown)
fmt-check:
    treefmt --fail-on-change --no-cache

# Run clippy lints
lint:
    cargo clippy --all-targets --all-features -- -D warnings

# Find dead Nix code, skipping the generated Cargo.nix
lint-nix:
    deadnix --fail nix/ flake.nix

# Run all tests
test:
    cargo test --all-features

# Build the binary
build:
    cargo build --release --all-features

# Generate documentation
doc *args='':
    cargo doc --no-deps --all-features {{args}}

readme_args := "--project-root crates/headless-ghostty --input crates/headless-ghostty/src/lib.rs --template README.tpl --no-title --no-license --no-badges"

# Regenerate README.md from the crate docs
readme:
    cargo readme {{readme_args}} -o README.md

# Check README.md is in sync with the crate docs
readme-check:
    cargo readme {{readme_args}} | diff - README.md

# Regenerate Cargo.nix from Cargo.toml/Cargo.lock
cargo-nix:
    cargo-nix

# Check Cargo.nix is in sync with Cargo.toml/Cargo.lock
cargo-nix-check:
    cargo-nix --check

crate := "headless-ghostty"
release_repo := "sshine/headless-ghostty"
linux_targets := "x86_64-unknown-linux-musl aarch64-unknown-linux-musl"
macos_target := "aarch64-apple-darwin"
ci_workflow := "rust.yml"
ci_url := "https://github.com/sshine/headless-ghostty/actions?query=branch%3Amain"

# Assert the release tag names the version cargo would publish
check-version version:
    @pkgid="$(cargo pkgid -p {{crate}})"; crate="v${pkgid##*#}"; \
    if [ "$crate" != "{{version}}" ]; then \
        echo "tag {{version}} does not match crate version $crate" >&2; exit 1; \
    fi

# Build the static musl release artifact for the host architecture into dist/
dist-linux version: (check-version version)
    ./scripts/dist-linux.sh {{version}} "$(uname -m | sed 's/^arm64$/aarch64/')"-unknown-linux-musl

# Build both Linux tarballs locally (only on a machine that can build both)
dist version: (check-version version)
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf dist && mkdir -p dist
    for target in {{linux_targets}}; do
        ./scripts/dist-linux.sh "{{version}}" "$target"
    done
    ls -1 dist

# Build one Linux target into dist/ from a native runner
dist-target version target: (check-version version)
    ./scripts/dist-linux.sh {{version}} {{target}}

# Build the macOS aarch64 tarball on a Mac (under nix develop)
dist-macos version: (check-version version)
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p dist
    nix build .#default --out-link result-macos
    name="{{crate}}-{{version}}-{{macos_target}}"
    tar -czf "dist/$name.tar.gz" -C result-macos/bin {{crate}}
    ( cd dist && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256" )
    ls -1 dist

# Print the SRI hashes nix/binary.nix pins, read from the published release
release-hashes version:
    #!/usr/bin/env bash
    set -euo pipefail
    for target in {{linux_targets}} {{macos_target}}; do
        case "$target" in
            *-apple-darwin) system="aarch64-darwin" ;;
            x86_64-*) system="x86_64-linux" ;;
            aarch64-*) system="aarch64-linux" ;;
            *) echo "no Nix system name for $target" >&2; exit 1 ;;
        esac
        url="https://github.com/{{release_repo}}/releases/download/{{version}}/{{crate}}-{{version}}-$target.tar.gz"
        hash="$(nix store prefetch-file --json --hash-type sha256 "$url" | jq -r .hash)"
        printf '"%s" = "%s";\n' "$system" "$hash"
    done

# Print the SRI lines from a local dist/, for an offline check
dist-hashes:
    #!/usr/bin/env bash
    set -euo pipefail
    for target in {{linux_targets}} {{macos_target}}; do
        case "$target" in
            *-apple-darwin) system="aarch64-darwin" ;;
            x86_64-*) system="x86_64-linux" ;;
            aarch64-*) system="aarch64-linux" ;;
            *) echo "no Nix system name for $target" >&2; exit 1 ;;
        esac
        archive=(dist/{{crate}}-*-"$target".tar.gz)
        if [ ! -e "${archive[0]}" ]; then
            echo "no tarball for $target in dist/" >&2
            exit 1
        fi
        hash="$(nix hash file --sri --type sha256 "${archive[0]}")"
        printf '"%s" = "%s";\n' "$system" "$hash"
    done

# Tag the current commit and push the tag, which starts the release
tag version: (check-version version)
    #!/usr/bin/env bash
    set -euo pipefail
    tag="{{version}}"

    if [ -n "$(git status --porcelain)" ]; then
        echo "working tree is dirty; commit or stash first" >&2
        exit 1
    fi
    if [ "$(git rev-parse --abbrev-ref HEAD)" != "main" ]; then
        echo "not on main; a release tag names a commit on main" >&2
        exit 1
    fi

    git fetch --quiet origin main
    git fetch --quiet --tags origin
    if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]; then
        echo "HEAD is not origin/main; push main, or check out the commit main points at" >&2
        exit 1
    fi
    if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
        echo "tag $tag already exists locally" >&2
        exit 1
    fi
    if git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null 2>&1; then
        echo "tag $tag already exists on origin" >&2
        exit 1
    fi

    if command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
        conclusion="$(gh run list --branch main --workflow "{{ci_workflow}}" --limit 1 --json conclusion --jq '.[0].conclusion // ""')"
        if [ "$conclusion" != "success" ]; then
            echo "the latest run on main concluded '${conclusion:-none}'; wait for green:" >&2
            gh run list --branch main --limit 5
            exit 1
        fi
    elif [ "${CONFIRM:-}" != "green" ]; then
        echo "gh is not available, so main's CI state cannot be read." >&2
        echo "Check {{ci_url}} and rerun with CONFIRM=green." >&2
        exit 1
    fi

    git tag -a "$tag" -m "$tag"
    git push origin "$tag"

# Run CI checks locally
ci: fmt-check lint lint-nix test doc readme-check cargo-nix-check build
    @echo "All CI checks passed!"

# Watch for changes and run tests
watch:
    cargo watch -x test

# Clean build artifacts
clean:
    cargo clean
