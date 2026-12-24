#!/bin/sh
# Installs the lattice command on macOS or Linux from a GitHub release, after checking its SHA-256.
#
#   sh install.sh v0.4.0 [folder]
#
# The folder is ~/.local/bin unless you name another. Nothing else is changed. Set
# LATTICE_ASSETS to a folder with the archive and its checksum to install without a download.
set -eu

fail() {
    echo "lattice: $1" >&2
    exit 1
}

version=${1:-}
folder=${2:-"$HOME/.local/bin"}
echo "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || fail "name a release, as in: sh install.sh v0.4.0"

case "$(uname -s)" in
    Darwin) system=macos ;;
    Linux) system=linux ;;
    *) fail "there is no release for $(uname -s); see docs/install.md" ;;
esac
case "$(uname -m)" in
    x86_64 | amd64) machine=x64 ;;
    arm64 | aarch64) machine=arm64 ;;
    *) fail "there is no release for $(uname -m); see docs/install.md" ;;
esac

archive="lattice-$system-$machine.tar.gz"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT

for name in "$archive" "$archive.sha256"; do
    if [ -n "${LATTICE_ASSETS:-}" ]; then
        cp "$LATTICE_ASSETS/$name" "$temp/$name"
    else
        curl --proto '=https' --tlsv1.2 -fsSL -o "$temp/$name" \
            "https://github.com/0xPolybit/lattice/releases/download/$version/$name" ||
            fail "could not download $name for $version"
    fi
done

cd "$temp"
if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$archive")
else
    actual=$(shasum -a 256 "$archive")
fi
[ "${actual%% *}" = "$(cat "$archive.sha256")" ] ||
    fail "the checksum does not match, so nothing was installed"

tar -xzf "$archive"
[ "$(./lattice --version)" = "lattice ${version#v}" ] || fail "the program is not version $version"

mkdir -p "$folder"
cp lattice "$folder/lattice.new"
mv -f "$folder/lattice.new" "$folder/lattice"
echo "Installed lattice ${version#v} in $folder"
case ":$PATH:" in
    *":$folder:"*) ;;
    *) echo "Add it to your PATH: export PATH=\"$folder:\$PATH\"" ;;
esac
