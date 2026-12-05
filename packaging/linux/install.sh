#!/bin/sh
# Install Orgarium for this user: the program in ~/.local/bin, and its menu
# entry, icons and the Org file type in ~/.local/share.
#
#   ./install.sh [--prefix DIR]               install under DIR, ~/.local by default
#   ./install.sh --uninstall [--prefix DIR]   remove what an install put there
#
# Installing over a running app is safe; the new version runs from its next start.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=$HOME/.local
uninstall=
while [ $# -gt 0 ]; do
	case $1 in
	--prefix) prefix=${2:?--prefix needs a folder}; shift 2 ;;
	--prefix=*) prefix=${1#*=}; shift ;;
	--uninstall) uninstall=1; shift ;;
	-h | --help) sed -n '/^set -eu/q; 2,$s/^# \{0,1\}//p' "$0"; exit 0 ;;
	*) echo "install.sh: unknown option $1" >&2; exit 2 ;;
	esac
done
case $prefix in /*) ;; *) prefix=$PWD/$prefix ;; esac
bin=$prefix/bin/orgarium
share=$prefix/share
# The menu entry, icons and file type, as paths under share.
data=$(cd "$here/share" && find applications icons mime -type f | sort)

refresh() {
	if command -v update-desktop-database >/dev/null; then
		update-desktop-database -q "$share/applications" || true
	fi
	if command -v update-mime-database >/dev/null; then
		update-mime-database "$share/mime" || true
	fi
	# Only update an icon cache that is already there: a cache made here
	# would go stale when other apps add icons without updating it.
	if [ -d "$share/icons/hicolor" ]; then touch "$share/icons/hicolor"; fi
	if [ -f "$share/icons/hicolor/icon-theme.cache" ] && command -v gtk-update-icon-cache >/dev/null; then
		gtk-update-icon-cache -qtf "$share/icons/hicolor" || true
	fi
}

if [ -n "$uninstall" ]; then
	rm -f "$bin"
	for f in $data; do rm -f "$share/$f"; done
	refresh
	echo "Removed Orgarium from $prefix."
	exit 0
fi

mkdir -p "$prefix/bin"
# Copy, then rename, so a running app keeps its old file.
cp "$here/bin/orgarium" "$bin.new"
chmod 755 "$bin.new"
mv -f "$bin.new" "$bin"
for f in $data; do
	mkdir -p "$(dirname "$share/$f")"
	case $f in
	# The menu runs the program by its full path, since the session's PATH
	# may not have $prefix/bin in it.
	*.desktop) BIN=$bin awk '
		/^Exec=/ { print "Exec=\"" ENVIRON["BIN"] "\" %F"; next }
		/^TryExec=/ { print "TryExec=" ENVIRON["BIN"]; next }
		{ print }' "$here/share/$f" >"$share/$f" ;;
	*) cp "$here/share/$f" "$share/$f" ;;
	esac
done
refresh
echo "Installed Orgarium $("$bin" --version | cut -d' ' -f2) in $prefix."
case ":$PATH:" in
*":$prefix/bin:"*) ;;
*) echo "Add $prefix/bin to PATH to run orgarium from a terminal." ;;
esac
