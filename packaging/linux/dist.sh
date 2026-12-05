#!/bin/sh
# Build the release and pack it, with install.sh, as the tarball
# target/dist/orgarium-VERSION-ARCH-linux.tar.gz. Needs rsvg-convert.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
cargo build --release --locked -p app --bin orgarium
version=$(target/release/orgarium --version | cut -d' ' -f2)
name=orgarium-$version-$(uname -m)-linux
stage=target/dist/$name
rm -rf "$stage" "$stage.tar.gz"
mkdir -p "$stage/bin" "$stage/share/applications" "$stage/share/mime/packages"
cp target/release/orgarium "$stage/bin/"
cp packaging/linux/install.sh LICENSE "$stage/"
cp packaging/linux/orgarium.desktop "$stage/share/applications/"
cp packaging/linux/orgarium-mime.xml "$stage/share/mime/packages/orgarium.xml"
packaging/icons.sh hicolor "$stage/share"
tar --owner=0 --group=0 --mode=u+rwX,go+rX,go-w -C target/dist -czf "$stage.tar.gz" "$name"
echo "$stage.tar.gz"
