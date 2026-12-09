#!/usr/bin/env bash
# Render each note in crates/page/look/shots to target/look/NAME.png, in a
# private Xvfb display with the software Vulkan driver. Run from the
# repository root: `make look`. Needs Xvfb and ffmpeg.
set -euo pipefail
WIDTH=980
HEIGHT=${LOOK_HEIGHT:-1400}
OUT=${LOOK_OUT:-target/look}
BIN=${CARGO_TARGET_DIR:-target}/debug/examples/text_page
XVFB_WHO=look
. "$(dirname "$0")/../../../tools/xvfb.sh"

cargo build -p note-page --example text_page
mkdir -p "$OUT"

# Byte offset of the first `text` (underscores for spaces) in `note`.
offset() {
	grep -b -o -F -m1 "${2//_/ }" "$1" | head -1 | cut -d: -f1
}

xvfb_start "${WIDTH}x${HEIGHT}" || exit 1
app=
trap 'kill $app $XVFB_PID 2>/dev/null || true' EXIT
while read -r name note from to; do
	case "$name" in '' | '#'*) continue ;; esac
	args=("$note" --height "$HEIGHT")
	if [ "${from:-}" != "${from#@}" ]; then
		a=$(offset "$note" "${from#@}")
		args+=(--select "$a..$a")
	elif [ -n "${from:-}" ]; then
		a=$(offset "$note" "$from")
		b=$(($(offset "$note" "$to") + ${#to}))
		args+=(--select "$a..$b")
	fi
	env -u WAYLAND_DISPLAY DISPLAY=":$XVFB_DISPLAY" "$BIN" "${args[@]}" </dev/null >/dev/null 2>&1 &
	app=$!
	xvfb_wait_window "$app" "$name" || exit 1
	xvfb_capture "$OUT/$name.png" "${WIDTH}x${HEIGHT}" || exit 1
	kill "$app" 2>/dev/null || true
	wait "$app" 2>/dev/null || true
	echo "$OUT/$name.png"
done <crates/page/look/shots
