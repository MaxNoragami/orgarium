#!/bin/sh
# Draw the app icon from assets/logo/tile-orange.svg. Needs rsvg-convert,
# and python3 for the Windows icon.
#
#   packaging/icons.sh hicolor DIR   the hicolor theme under DIR/icons/hicolor
#   packaging/icons.sh ico           packaging/windows/orgarium.ico, which is
#                                    committed so a Windows build needs no tools
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
svg=$root/assets/logo/tile-orange.svg

hicolor() {
	theme=$1/icons/hicolor
	mkdir -p "$theme/scalable/apps"
	cp "$svg" "$theme/scalable/apps/orgarium.svg"
	for n in 16 24 32 48 64 128 256 512; do
		mkdir -p "$theme/${n}x$n/apps"
		rsvg-convert -w "$n" -h "$n" -o "$theme/${n}x$n/apps/orgarium.png" "$svg"
	done
}

ico() {
	tmp=$(mktemp -d)
	trap 'rm -rf "$tmp"' EXIT
	for n in 16 20 24 32 40 48 64 256; do
		rsvg-convert -w "$n" -h "$n" -o "$tmp/$n.png" "$svg"
	done
	# An ICO file is a header, one entry per size, then the PNGs as they are.
	python3 - "$root/packaging/windows/orgarium.ico" "$tmp"/*.png <<'EOF'
import struct, sys
out, pngs = sys.argv[1], sorted(sys.argv[2:], key=lambda p: int(p.rsplit("/", 1)[1][:-4]))
blobs = [open(p, "rb").read() for p in pngs]
head = struct.pack("<HHH", 0, 1, len(blobs))
offset = len(head) + 16 * len(blobs)
entries = b""
for blob in blobs:
    w, h = struct.unpack(">II", blob[16:24])
    entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(blob), offset)
    offset += len(blob)
open(out, "wb").write(head + entries + b"".join(blobs))
EOF
}

case ${1-} in
hicolor) hicolor "${2:?usage: icons.sh hicolor DIR}" ;;
ico) ico ;;
*) echo 'usage: icons.sh hicolor DIR | ico' >&2; exit 2 ;;
esac
