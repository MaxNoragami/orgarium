XVFB_TOOLS=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
XVFB_WHO=${XVFB_WHO:-${0##*/}}
export VK_ICD_FILENAMES=${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}

xvfb_start() {
	local size=$1 n
	for n in $(seq 90 140); do
		[ -e "/tmp/.X$n-lock" ] && continue
		setsid Xvfb ":$n" -screen 0 "${size}x24" -nolisten tcp </dev/null >/dev/null 2>&1 &
		XVFB_PID=$!
		sleep 1
		if kill -0 "$XVFB_PID" 2>/dev/null; then
			XVFB_DISPLAY=$n
			return 0
		fi
	done
	echo "$XVFB_WHO: no free X display" >&2
	return 1
}

xvfb_wait_window() {
	local app=$1 what=$2 alive=yes
	for _ in $(seq 120); do
		DISPLAY=":$XVFB_DISPLAY" python3 -I "$XVFB_TOOLS/mapped.py" && return 0
		kill -0 "$app" 2>/dev/null || {
			alive=no
			break
		}
		sleep 0.5
	done
	echo "$XVFB_WHO: no window on :$XVFB_DISPLAY for $what (app still running: $alive)" >&2
	return 1
}

xvfb_capture() {
	local png=$1 size=$2 filter=${3:-} dir name raw prev="" sum
	dir=$(dirname "$png")
	name=$(basename "$png")
	raw="$dir/.raw-$name"
	rm -f "$raw"
	sleep 1
	for _ in $(seq 20); do
		if ffmpeg -nostdin -loglevel error -y -f x11grab -draw_mouse 0 \
			-video_size "$size" -i ":$XVFB_DISPLAY" -frames:v 1 "$raw"; then
			sum=$(md5sum <"$raw")
			[ "$sum" = "$prev" ] && break
			prev=$sum
		fi
		sleep 1
	done
	[ -f "$raw" ] || {
		echo "$XVFB_WHO: no frame for $png" >&2
		return 1
	}
	if xvfb_blank "$raw"; then
		rm -f "$raw"
		echo "$XVFB_WHO: $png is one flat colour" >&2
		return 1
	fi
	if [ -n "$filter" ]; then
		ffmpeg -nostdin -loglevel error -y -i "$raw" -vf "$filter" "$dir/.cut-$name" || {
			rm -f "$raw"
			return 1
		}
		mv "$dir/.cut-$name" "$raw"
	fi
	sync "$raw"
	mv "$raw" "$png"
}

xvfb_blank() {
	local low high
	read -r low high < <(ffmpeg -nostdin -loglevel error -i "$1" -vf signalstats,metadata=print:file=- -f null - |
		grep -E 'YMIN|YMAX' | cut -d= -f2 | tr '\n' ' ')
	[ $((high - low)) -lt 16 ]
}
