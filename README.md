# Masakado

A work-in-progress Linux frontend for Shin Megami Tensei IV (USA). Requires your own decrypted CTR-P-AMXE cartridge. No game data or generated game code is included. The engine is pinned to Dagda via the `engine` submodule.

```sh
git submodule update --init
./scripts/build.sh
target/release/masakado --game "$ROM" --verify
target/release/masakado --game "$ROM" --data "$HOME/.local/share/masakado"
```

Use the arrows for menus, WASD to move, Enter/Escape to confirm/cancel, X/Y for the other face buttons, Q/E for shoulders, Space/Backspace for Start/Select. Hold F1 or the right trigger to see the common controls for the current screen. Hold Tab or the left trigger to inspect the touch screen and use the mouse to tap. F11 toggles fullscreen and F10 quits.

In **Camp → Item**, click the upper or lower half of the scrollbar to move the cursor by one page without using an item. Click an item row to select and confirm it.

During live play, press **F6 or L3** to pause. Use the D-pad or left stick to choose a row and change its value. Resume with Escape, B or the settings shortcut. Quit game asks for confirmation. Save in the game before quitting.

Volume, mute, display mode and frame interpolation take effect on resume. Resolution and aspect ratio take effect at the next launch. Try **2x at 16:10 on Steam Deck**. The UI keeps its full resolution. Follow launcher uses fullscreen in Big Picture and a window elsewhere. F11 changes the current session only.

Open **Control bindings** in the pause menu to change a gameplay key or controller button. Choose the keyboard or controller column, confirm, then press the new input. If another action uses it, the two bindings swap. Cancel capture with Esc, L3 or a click. The pause menu always uses its original controls. Resume to save changes. F1, F6, F10, F11, Tab, L3 and the triggers keep their system functions.

Preferences live in `settings.toml` under the data directory. Explicit launch arguments take priority. Console mode, verification, headless runs and replays ignore this file.

Click the minimap, press M or click the right stick to open Mapper. The minimap fades when a field prompt overlaps it. At a large gate it can fold down to the location name. Click the visible name or use the shortcut to open Mapper. **The game keeps running.** Drag the map or pan with WASD, the arrows, the left stick or the D-pad.

| Mapper | Keyboard | Steam Deck |
| --- | --- | --- |
| Floor up / down | Q / E | LB / RB |
| Toggle zoom | Enter | A |
| Return to your position | X | Y |
| Close | Esc or M | B or right stick |

On the Tokyo overworld, the sidebar shows the roads you have explored. The cyan arrow marks your position and the amber outline shows the area in view. Press Center to find yourself after panning. Floor and zoom controls are available in dungeons.

Mapper sends touch input to the game. When you browse another floor, the heading names the explored areas on that floor and the footer shows where you are. Closing Mapper preserves the viewed floor, zoom and pan. An amber minimap title means you are viewing another floor. Use Center to return to your floor without changing the zoom.

For deterministic diagnostics use an isolated directory and a recording with its original clock.

```sh
target/release/masakado --game "$ROM" --data "$RUN" --console --headless \
    --raw-replay inputs.txt --frames 1800 --dump 540,900,1800 --trace
```

Captures are in `$RUN/captures`. Console mode disables custom projection and interpolation. The native UI is under development. Use the diagnostic mode for original screen comparisons. Saves live in `$RUN/user`. Local replay checkpoints require the same input and a separate copy of the matching user tree.

## Save backups

At the start of live play Masakado backs up the current `user` directory under `backups` in the same profile. Both cartridge slots and ExtData stay together. Unchanged files reuse an existing verified backup. Automated replays and headless tests skip the startup backup. Settings are independent of saves.

Open **F6 or L3 → Save backups** to back up the last in-game save or browse earlier copies. Each row shows the local backup time and both slot previews. Use left and right to page through the list. Select a row, then choose **Restore** to replace both slots and ExtData and restart at the title screen. The prompt defaults to **Cancel**. Unsaved progress is lost on restart.

For command-line management, close the game first. Supply the same data directory you use to play.

```sh
target/release/masakado --data "$PROFILE" --backup
target/release/masakado --data "$PROFILE" --list-backups
target/release/masakado --data "$PROFILE" --restore "$ID"
```

Use the full ID in the first column of the backup list. Restoring replaces the complete `user` directory. Masakado verifies the selected copy and backs up the current one before the swap. Backups remain on the same drive. Copy the profile elsewhere for protection against drive failure.

### New Game Plus

After the credits, highlight a restart option to see what carries over. **Reincarnation Restart** keeps your level, skills, equipment, Macca and App Points. **New Life Restart** starts at level 1. Both retain your Demon Compendium. You can reread the explanation before choosing.

Save to the other slot if you want to keep your last pre-ending save. When overwriting a slot, advance the message with A or Enter, then choose Yes or No. Wait for **Save complete**. To start the next cycle, choose **Load Game** and select the slot marked **Clear Data**. The backup browser also shows this marker.

## Steam Deck

Build a portable x86-64 binary with `./scripts/build-linux.sh` on a Linux host with Podman and rustup stable. The Ubuntu 22.04 container writes `target/linux/release/masakado`. Use that executable in place of the workstation build on Steam Deck. Supply the game locally and keep the data directory across upgrades.

### Frame timing diagnostics

On displays near 60 Hz or an integer multiple, Masakado normally aligns two interpolated views to scanout. With the experimental `MASAKADO_SAMPLING=adaptive` mode, if several pairs of frames approach the time budget, the renderer temporarily reuses the game’s original endpoint alongside the interpolated midpoint. Resolution, audio and game timing stay the same. The switch can shift a moving object by part of one refresh.

The experimental `MASAKADO_SAMPLING=ramp` mode uses midpoint pairs for most of the interval between refresh corrections. Over the last 24 guest ticks before a correction, it gradually shifts the motion samples to make room for the extra picture. During that transition the renderer does the same extra work as phased sampling.

For a 60 Hz stress test, copy the matching `wcheck/user` save tree to a fresh run directory and replay the first 11800 ticks of `58-breakfast.txt`. Check enemy arrival around tick 5486, then the camera turn and return to movement at ticks 10762–10891. Compare the busiest 60 consecutive ticks as well as the full run. Use a fresh copy of the same save for each run and vary one of resolution, sampling mode or engine revision at a time.

Use `MASAKADO_TIMING=1` on a bounded desktop replay to record `timing.tsv`. The `midpoint` column marks requests for the lower-cost path. `between` records actual intermediate frames and `extra` counts refresh corrections. For comparisons, use `MASAKADO_SAMPLING=phased` or `MASAKADO_SAMPLING=midpoint` with the same replay, refresh rate and resolution. Both modes retain refresh corrections. The default remains `phased`.

To inspect the motion around a correction, enable `MASAKADO_DUMP_EXTRA=1` alongside `--dump` on a desktop replay. When a requested tick presents twice, `captures/screen-N.ppm` is followed by `captures/extra-N.ppm`. Readback interrupts pacing. Use a separate run without captures for performance measurements.
