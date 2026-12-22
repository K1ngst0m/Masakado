#!/usr/bin/env bash
# Build against Ubuntu 22.04 on x86-64. Mount only the source tree and local Rust caches.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -f engine/scripts/Containerfile && -x engine/scripts/cmake-sdl && -f engine/scripts/sdl.cmake ]] || {
    echo 'Run git submodule update --init before building.' >&2
    exit 1
}
toolchain=$(rustc +stable --print sysroot)
cache=${CARGO_HOME:-"$HOME/.cargo"}
out="$PWD/target/linux"
mkdir -p "$out"
cargo +stable fetch --locked --target x86_64-unknown-linux-gnu
image=localhost/masakado-build:22.04
podman build -t "$image" -f engine/scripts/Containerfile engine/scripts
mounts=()
for src in Cargo.lock Cargo.toml src scripts engine profiles build.rs assets examples; do
    if [[ -e $src ]]; then mounts+=(-v "$PWD/$src:/src/$src:ro"); fi
done
podman run --rm --network=none "${mounts[@]}" -v "$out:/out:rw" -v "$toolchain:/toolchain:ro" \
    -v "$cache/registry:/root/.cargo/registry:ro" -e CARGO_TARGET_DIR=/out \
    -e CMAKE=/src/engine/scripts/cmake-sdl -e CARGO_BUILD_JOBS -e RAYON_NUM_THREADS \
    "$image" "$@"
