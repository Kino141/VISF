#!/usr/bin/env sh
# Builds libvisf.so and assembles the PengVIn mod package folder:
#   dist/visf/{mod.toml, libvisf.so, packs/...}
# Usage (from the repo root or anywhere):
#   sh pengvin/package.sh                 # builds + assembles dist/visf
#   sh pengvin/package.sh /path/to/mods   # also installs into PengVIn's title.mods folder
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)

cargo build --release --manifest-path "$here/Cargo.toml"

out="$root/dist/visf"
rm -rf "$out"
mkdir -p "$out"
cp "$here/mod.toml" "$out/"
cp "$here/target/release/libvisf.so" "$out/"
cp -R "$root/packs" "$out/packs"
echo "assembled $out"

if [ "${1:-}" != "" ]; then
    dest="$1/visf"
    mkdir -p "$dest"
    cp "$out/mod.toml" "$out/libvisf.so" "$dest/"
    rm -rf "$dest/packs"
    cp -R "$out/packs" "$dest/packs"
    echo "installed into $dest (settings and logs stay in $1/.pengvin/)"
fi
