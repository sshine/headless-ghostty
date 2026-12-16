#!/usr/bin/env bash
# Closed-loop demo: use headless-ghostty to screenshot intron rendering an
# inline Kitty image preview, then optionally click it to open the modal.
#
# Usage:
#   examples/intron-image-preview.sh [--out DIR] [--intron DIR] [--headless PATH]
#
# Defaults to the current checkout of headless-ghostty and ../nursery/intron.
set -euo pipefail

out=${TMPDIR:-/tmp}/headless-ghostty-intron
intron=${HOME}/Projects/nursery/intron
headless=headless-ghostty

while (($#)); do
	case $1 in
	--out)
		out=${2:?--out needs a directory}
		shift 2
		;;
	--intron)
		intron=${2:?--intron needs a directory}
		shift 2
		;;
	--headless)
		headless=${2:?--headless needs a binary}
		shift 2
		;;
	-h | --help)
		sed -n '2,10p' "$0"
		exit 0
		;;
	*)
		echo "unknown option: $1" >&2
		exit 2
		;;
	esac
done

mkdir -p "$out"
root="$out/xdg"
rm -rf "$root"
mkdir -p "$root"/{config,data,state,runtime}

if [[ ! -x $headless ]] && ! command -v "$headless" >/dev/null; then
	echo "headless-ghostty not found: $headless" >&2
	exit 1
fi
if [[ ! -x $intron/target/debug/intron ]]; then
	(cd "$intron" && cargo build -p intron)
fi

run_capture() {
	local output=$1
	shift
	"$headless" \
		--cols 120 --rows 40 --cell-width 10 --cell-height 20 \
		--cwd "$intron" \
		--output "$output" \
		--json "${output%.png}.json" \
		--env XDG_CONFIG_HOME="$root/config" \
		--env XDG_DATA_HOME="$root/data" \
		--env XDG_STATE_HOME="$root/state" \
		--env XDG_RUNTIME_DIR="$root/runtime" \
		--timeout 30 \
		"$@" \
		-- "$intron/target/debug/intron" --provider mock --log-level error
}

run_capture "$out/intron-preview.png" \
	--step 'wait:Scripted' \
	--step 'send:,(image/preview! "docs/screenshot-chat.png")\r' \
	--step 'wait-image:1' \
	--step 'sleep:1' \
	--assert-text 'screenshot-chat\.png' \
	--assert-image-count 1

# Click inside the preview (row 4..20, columns 3..45 in the 120x40 layout)
# to open the enlarged modal viewer.
run_capture "$out/intron-viewer.png" \
	--step 'wait:Scripted' \
	--step 'send:,(image/preview! "docs/screenshot-chat.png")\r' \
	--step 'wait-image:1' \
	--step 'sleep:0.5' \
	--step 'click:20,10' \
	--step 'sleep:0.5' \
	--assert-text 'click or Esc to close' \
	--assert-image-count 2

printf 'wrote %s and %s\n' "$out/intron-preview.png" "$out/intron-viewer.png"
