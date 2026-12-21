# Replay and frame timing

For deterministic diagnostics use an isolated directory and a recording with its original clock.

```sh
target/release/masakado --game "$ROM" --data "$RUN" --console --headless \
    --raw-replay inputs.txt --frames 1800 --dump 540,900,1800 --trace
```

Captures are in `$RUN/captures`. Console mode disables custom projection and interpolation. The native UI is under development. Use the diagnostic mode for original screen comparisons. Saves live in `$RUN/user`. Local replay checkpoints require the same input and a separate copy of the matching user tree.

## Frame timing diagnostics

On displays near 60 Hz or an integer multiple, Masakado normally aligns two interpolated views to scanout. With the experimental `MASAKADO_SAMPLING=adaptive` mode, if several pairs of frames approach the time budget, the renderer temporarily reuses the game’s original endpoint alongside the interpolated midpoint. Resolution, audio and game timing stay the same. The switch can shift a moving object by part of one refresh.

The `MASAKADO_SAMPLING=ramp` mode uses midpoint pairs for most of the interval between refresh corrections. Over the last 24 guest ticks before a correction, it gradually shifts the motion samples to make room for the extra picture. During that transition the renderer does the same extra work as phased sampling.

Use a fresh copy of the same save for each run. Vary one of resolution, sampling mode or engine revision at a time. Compare the busiest 60 consecutive ticks as well as the full run.

Use `MASAKADO_TIMING=1` on a bounded desktop replay to record `timing.tsv`. The `midpoint` column marks requests for the lower-cost path. `between` records actual intermediate frames and `extra` counts refresh corrections. For comparisons, use `MASAKADO_SAMPLING=phased` or `MASAKADO_SAMPLING=midpoint` with the same replay, refresh rate and resolution. Both modes retain refresh corrections. Interactive Steam Deck sessions with interpolation use `ramp` at supported refresh rates. Replays and other systems default to `phased`. Set the mode explicitly to compare results.

To inspect the motion around a correction, enable `MASAKADO_DUMP_EXTRA=1` alongside `--dump` on a desktop replay. When a requested tick presents twice, `captures/screen-N.ppm` is followed by `captures/extra-N.ppm`. Readback interrupts pacing. Use a separate run without captures for performance measurements.

## Vulkan startup memory errors

If the shared Vulkan renderer runs out of device memory on an SDL allocation during startup, Masakado retries once with SDL upload. The log shows `presentation=sdl-upload`. This does not change your settings. To select this path before launch, set `MASAKADO_READBACK=1`.

The bundled SDL build can also retry a failed buffer allocation on another compatible memory heap. When rebuilding from a tree with cached SDL objects from before this change, run `cargo clean --release -p sdl3-sys` against the relevant target directory before using the build scripts.
