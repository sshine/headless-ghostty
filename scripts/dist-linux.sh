#!/usr/bin/env bash
# Build one static musl Linux tarball on its native architecture.
# Uses the runner's rustup toolchain for the musl target and Nix only for a
# musl-linked libghostty-vt dev output. Usage:
#   dist-linux.sh v0.1.0 x86_64-unknown-linux-musl
set -euo pipefail

version=${1:?usage: dist-linux.sh VERSION TARGET}
target=${2:?usage: dist-linux.sh VERSION TARGET}
repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo_root"

case "$target" in
	x86_64-unknown-linux-musl) expected='x86_64' ;;
	aarch64-unknown-linux-musl) expected='arm64|aarch64' ;;
	*) echo "dist-linux: unsupported target: $target" >&2; exit 2 ;;
esac
arch=$(uname -m)
if ! printf '%s\n' "$arch" | grep -Eq "^($expected)$"; then
	echo "dist-linux: $target must be built natively, not on $arch" >&2
	exit 2
fi

manifest="v$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [[ $manifest != "$version" ]]; then
	echo "dist-linux: tag $version does not match crate version $manifest" >&2
	exit 1
fi

if command -v rustup >/dev/null 2>&1; then
	rustup target add "$target"
fi

# The C shim is compiled by the host C compiler for the same CPU architecture;
# rustc links it with the musl self-contained CRT.
case "$target" in
	x86_64-unknown-linux-musl)
		export CC_x86_64_unknown_linux_musl=cc
		export AR_x86_64_unknown_linux_musl=ar
		export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=cc
		;;
	aarch64-unknown-linux-musl)
		export CC_aarch64_unknown_linux_musl=cc
		export AR_aarch64_unknown_linux_musl=ar
		export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=cc
		;;
esac

LIBGHOSTTY_VT_DEV=$(nix build .#libghostty-vt-musl-dev --no-link --print-out-paths)
export LIBGHOSTTY_VT_DEV

mkdir -p dist
cargo build --release --locked --target "$target" -p headless-ghostty
name="headless-ghostty-${version}-${target}"
tar -czf "dist/${name}.tar.gz" -C "target/${target}/release" headless-ghostty
( cd dist && sha256sum "${name}.tar.gz" > "${name}.tar.gz.sha256" )
ls -1 "dist/${name}.tar.gz" "dist/${name}.tar.gz.sha256"
