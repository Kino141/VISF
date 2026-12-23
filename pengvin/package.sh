#!/usr/bin/env sh
# Builds libbbc_mods.so (VISF as the BBC Mods core) and assembles the PengVIn mod folder:
#   dist/bbc-mods/{mod.toml, libbbc_mods.so, packs/...}
# Usage (from the repo root or anywhere):
#   sh pengvin/package.sh                 # builds + assembles dist/bbc-mods
#   sh pengvin/package.sh /path/to/mods   # also installs into PengVIn's title.mods folder
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)

cargo build --release --manifest-path "$here/Cargo.toml"

out="$root/dist/bbc-mods"
rm -rf "$out"
mkdir -p "$out"
cp "$here/mod.toml" "$out/"
cp "$here/target/release/libbbc_mods.so" "$out/"
cp -R "$root/packs" "$out/packs"
echo "assembled $out"

if [ "${1:-}" != "" ]; then
    dest="$1/bbc-mods"
    mkdir -p "$dest"
    cp "$out/mod.toml" "$out/libbbc_mods.so" "$dest/"
    rm -rf "$dest/packs"
    cp -R "$out/packs" "$dest/packs"
    echo "installed into $dest (settings and logs stay in $1/.pengvin/)"
    if [ -d "$1/visf" ]; then
        echo "NOTE: $1/visf/ is an older VISF install; delete it so VISF is not loaded twice."
    fi
fi
