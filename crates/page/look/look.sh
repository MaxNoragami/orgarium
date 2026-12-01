#!/usr/bin/env bash
# Render each note in crates/page/look/shots to target/look/NAME.png, in a
# private Xvfb display with the software Vulkan driver. Run from the
# repository root: `make look`. Needs Xvfb and ffmpeg.
set -euo pipefail
WIDTH=980
HEIGHT=${LOOK_HEIGHT:-1400}
OUT=${LOOK_OUT:-target/look}
BIN=${CARGO_TARGET_DIR:-target}/debug/examples/text_page
export VK_ICD_FILENAMES=${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}

cargo build -p note-page --example text_page
mkdir -p "$OUT"

# Start Xvfb on the first free display from :90; set XVFB and DISPLAY_NUM.
start_display() {
	for n in $(seq 90 140); do
		[ -e "/tmp/.X$n-lock" ] && continue
		Xvfb ":$n" -screen 0 "${WIDTH}x${HEIGHT}x24" -nolisten tcp >/dev/null 2>&1 &
		XVFB=$!
		sleep 1
		if kill -0 "$XVFB" 2>/dev/null; then
			DISPLAY_NUM=$n
			return
		fi
	done
	echo "look: no free X display" >&2
	exit 1
}

# Byte offset of the first `text` (underscores for spaces) in `note`.
offset() {
	grep -b -o -F -m1 "${2//_/ }" "$1" | head -1 | cut -d: -f1
}

# Wait until the app maps a window on the private display; fail if it never does.
wait_for_window() {
	local app=$1
	local alive=yes
	for _ in $(seq 120); do
		DISPLAY=":$DISPLAY_NUM" python3 -I crates/page/look/mapped.py && return
		kill -0 "$app" 2>/dev/null || { alive=no; break; }
		sleep 0.5
	done
	echo "look: no window on :$DISPLAY_NUM for $2 (app still running: $alive)" >&2
	exit 1
}

# Wait until two frames a second apart match, or 20 s pass; keep the last.
capture() {
	local png=$1 prev="" sum
	rm -f "$png"
	sleep 1
	for _ in $(seq 20); do
		if ffmpeg -nostdin -loglevel error -y -f x11grab -draw_mouse 0 \
			-video_size "${WIDTH}x${HEIGHT}" -i ":$DISPLAY_NUM" -frames:v 1 "$png"; then
			sum=$(md5sum <"$png")
			[ "$sum" = "$prev" ] && break
			prev=$sum
		fi
		sleep 1
	done
	[ -f "$png" ] || { echo "look: no frame for $png" >&2; exit 1; }
	blank "$png" && { echo "look: $png is one flat colour" >&2; exit 1; }
	return 0
}

# Whether `png` is one flat colour: the brightest and darkest pixels nearly match.
blank() {
	local stats
	stats=$(ffmpeg -nostdin -loglevel error -i "$1" -vf signalstats,metadata=print:file=- -f null - |
		grep -E 'YMIN|YMAX' | cut -d= -f2 | tr '\n' ' ')
	set -- $stats
	[ $(($2 - $1)) -lt 16 ]
}

start_display
app=
trap 'kill $app $XVFB 2>/dev/null || true' EXIT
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
	env -u WAYLAND_DISPLAY DISPLAY=":$DISPLAY_NUM" "$BIN" "${args[@]}" </dev/null >/dev/null 2>&1 &
	app=$!
	wait_for_window "$app" "$name"
	capture "$OUT/$name.png"
	kill "$app" 2>/dev/null || true
	wait "$app" 2>/dev/null || true
	echo "$OUT/$name.png"
done <crates/page/look/shots
