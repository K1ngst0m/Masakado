#!/usr/bin/env bash
# Only needed when replacing the SVG. Rasterize each size directly on the 16×16 grid.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
layers=()
for size in 256 128 64 48 32 24 16; do
    rsvg-convert -w "$size" -h "$size" masakado.svg -o "$tmp/$size.png"
    layers+=("$tmp/$size.png")
done
magick "${layers[@]}" -depth 8 "$tmp/masakado.ico"
cp "$tmp/256.png" masakado.png
cp "$tmp/masakado.ico" masakado.ico
