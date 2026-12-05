#!/bin/sh
# Download the latest Orgarium release for Linux, check it, and install it
# with its install.sh, which gets any arguments:
#
#   curl -fsSL https://github.com/andyp1xe1/orgarium/releases/latest/download/get.sh | sh
#   curl -fsSL .../get.sh | sh -s -- --prefix DIR
set -eu
base=https://github.com/andyp1xe1/orgarium/releases/latest/download

[ "$(uname -s)" = Linux ] || { echo "get.sh: this installs the Linux release" >&2; exit 1; }
case $(uname -m) in
x86_64 | amd64) arch=x86_64 ;;
aarch64 | arm64) arch=aarch64 ;;
*) echo "get.sh: there is no release for $(uname -m)" >&2; exit 1 ;;
esac

get() {
	curl -fsSLO "$base/$1" || { echo "get.sh: could not download $1" >&2; exit 1; }
}

here=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
# The checksums name every file of the release, so they give the tarball's name.
get SHA256SUMS
tarball=$(grep -o "orgarium-[^ ]*-$arch-linux\.tar\.gz$" SHA256SUMS) ||
	{ echo "get.sh: the latest release has no tarball for $arch" >&2; exit 1; }
get "$tarball"
grep " $tarball\$" SHA256SUMS | sha256sum -c --quiet - >&2
tar xzf "$tarball"
# From the caller's folder, so a relative --prefix means what the caller meant.
cd "$here"
sh "$tmp/${tarball%.tar.gz}/install.sh" "$@"
