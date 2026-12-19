#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
binary=target/release/masakado
mkdir -p dist
stage=$(mktemp -d dist/.stage.XXXXXXXX)
install -m755 "$binary" "$stage/masakado"
(cd "$stage" && sha256sum masakado > SHA256SUMS)
id=$(cut -c1-16 "$stage/SHA256SUMS")
dest=masakado-$id
if [[ -d dist/$dest ]]; then
    cmp "$stage/masakado" "dist/$dest/masakado"
    rm "$stage/masakado" "$stage/SHA256SUMS"
    rmdir "$stage"
else
    mv -T "$stage" "dist/$dest"
fi
ln -s "$dest" "dist/.latest-$$"
mv -Tf "dist/.latest-$$" dist/latest
echo "$PWD/dist/$dest/masakado"
