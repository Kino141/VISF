#!/usr/bin/env sh
# Builds libbbc_mods.so (VISF as the BBC Mods core) and assembles the PengVIn mod folder:
#   dist/bbc-mods/{mod.toml, libbbc_mods.so, packs/...}
# plus the separate mods, each its own folder (requires = ["bbc-mods"]):
#   dist/ragdoll/, dist/car-wardrobe/, dist/vi-body/, dist/witness/, dist/sex-crowd/, dist/lucia-shift/   {mod.toml, lib*.so}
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

# id  manifest-dir  package  library
separate="ragdoll mods/ragdoll ragdoll libragdoll.so
car-wardrobe mods/car-wardrobe car_wardrobe libcar_wardrobe.so
vi-body mods/vi-body vi-body libvi_body.so
witness mods/witness witness libwitness.so
sex-crowd mods/sex-crowd sex_crowd libsex_crowd.so
lucia-shift mods/lucia-shift lucia_shift liblucia_shift.so"
echo "$separate" | while read -r id dir pkg lib; do
    cargo build --release --manifest-path "$root/$dir/Cargo.toml" -p "$pkg" --target-dir "$here/target"
    rm -rf "$root/dist/$id"
    mkdir -p "$root/dist/$id"
    cp "$root/$dir/mod.toml" "$here/target/release/$lib" "$root/dist/$id/"
    echo "assembled $root/dist/$id"
done

if [ "${1:-}" != "" ]; then
    dest="$1/bbc-mods"
    mkdir -p "$dest"
    cp "$out/mod.toml" "$out/libbbc_mods.so" "$dest/"
    rm -rf "$dest/packs"
    cp -R "$out/packs" "$dest/packs"
    echo "installed into $dest (settings and logs stay in $1/.pengvin/)"
    for id in ragdoll car-wardrobe vi-body witness sex-crowd lucia-shift; do
        mkdir -p "$1/$id"
        cp "$root/dist/$id/"* "$1/$id/"
        echo "installed into $1/$id (optional: delete the folder or turn it off in the launcher)"
    done
    if [ -d "$1/visf" ]; then
        echo "NOTE: $1/visf/ is an older VISF install; delete it so VISF is not loaded twice."
    fi
fi
