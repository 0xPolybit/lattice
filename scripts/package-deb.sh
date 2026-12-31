#!/bin/sh
# Packages a built Linux lattice binary for Debian and Ubuntu.
#
#   sh scripts/package-deb.sh <binary> <amd64|arm64> <output.deb>
set -eu

binary=$1
architecture=$2
output=$3
version=$("$binary" --version | cut -d ' ' -f 2)

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
docs="$root/usr/share/doc/lattice-ontology"
install -D -m 755 "$binary" "$root/usr/bin/lattice"
install -D -m 644 LICENSE "$docs/copyright"
install -D -m 644 CHANGELOG.md "$docs/CHANGELOG.md"
mkdir "$root/DEBIAN"
# The binary links everything in. It reads the system's certificates to check a PostgreSQL server.
cat > "$root/DEBIAN/control" <<EOF
Package: lattice-ontology
Version: $version
Architecture: $architecture
Maintainer: Lattice <0xPolybit@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f 1)
Recommends: ca-certificates
Section: utils
Priority: optional
Homepage: https://github.com/0xPolybit/lattice
Description: Define an ontology in YAML, and check and query records with it
EOF
dpkg-deb --root-owner-group --build "$root" "$output"
