# Controls and save backups

Use the arrows for menus, WASD to move, Enter/Escape to confirm/cancel, X/Y for the other face buttons, Q/E for shoulders in menus, Space/Backspace for Start/Select. Hold F1 or, by default, the right trigger to see the common controls for the current screen. Hold Tab or the left trigger to inspect the touch screen and use the mouse to tap. F11 toggles fullscreen and F10 quits.

In **Camp → Item**, click the upper or lower half of the scrollbar to move the cursor by one page without using an item. Click an item row to select and confirm it.

When **FFWD** is available in a cutscene, hold **Y** on Steam Deck or Xbox, or **X** on the keyboard, for 2× playback. Release to return to normal speed. Choices pause fast-forward. If you remap **Extra**, use the new binding.

**Global fast forward** uses Left Shift by default. In the pause menu choose 1.5×, 2×, 2.5× or 3× and either hold or toggle. If you enable the right trigger for fast forward, F1 still shows controls. Actual speed depends on available rendering and CPU time.

**Field states** use F5 to store one point in exploration and F9 to return to it. Rebind both under **Control bindings**. Close the map or menu before using them. On a controller hold LT and tap LB to save or RB to load. Both buttons can be reassigned. The point persists across launches in quick/field.state. Use the same build, game, profile, mods and display settings. Changes to savedata or extdata block loading. Keep this file private and never import a state from another source. Recording, replay and console mode disable these keys. Keep using regular saves to carry progress between sessions.

During live play, press **F6 or L3** to pause. Use the D-pad or left stick to choose a row and change its value. Resume with Escape, B or the settings shortcut. Quit game asks for confirmation. Save in the game before quitting.

Volume, mute, display mode and frame interpolation take effect on resume. Resolution and aspect ratio take effect at the next launch. Try **2x at 16:10 on Steam Deck**. The UI keeps its full resolution. Follow launcher uses fullscreen in Big Picture and a window elsewhere. F11 changes the current session only.

Open **Control bindings** in the pause menu to change a gameplay key or controller button. Choose the keyboard or controller column, confirm, then press the new input. If another action uses it, the two bindings swap. Cancel capture with Esc, L3 or a click. The pause menu always uses its original controls. Resume to save changes. F1, F6, F10, F11, Tab, L3 and the triggers keep their system functions.

Preferences live in `settings.toml` under the data directory. Explicit launch arguments take priority. Console mode, verification, headless runs and replays ignore this file.

In 3D exploration, move the mouse to look around and use WASD to move relative to the camera. Left-click to attack, right-click to center, and press E or Enter to interact. Remapping Confirm or R disables the extra E shortcut. Hold Alt to click the HUD. Menus, dialogue, battles and Mapper release the cursor automatically.

Open **F6 or L3 → Camera** to adjust mouse sensitivity or invert the vertical mouse axis. The right stick turns and tilts the view. Press B or Esc to center it. **Classic** restores horizontal stick turning, Q/E and right-button dragging.

Click the minimap, press M or click the right stick to open Mapper. The minimap fades when a field prompt overlaps it. At a large gate it can fold down to the location name. Click the visible name or use the shortcut to open Mapper. **The game keeps running.** Drag the map or pan with WASD, the arrows, the left stick or the D-pad.

| Mapper | Keyboard | Steam Deck |
| --- | --- | --- |
| Floor up / down | Q / E | LB / RB |
| Toggle zoom | Enter | A |
| Return to your position | X | Y |
| Close | Esc or M | B or right stick |

On the Tokyo overworld, the sidebar shows the roads you have explored. The cyan arrow marks your position and the amber outline shows the area in view. Press Center to find yourself after panning. Floor and zoom controls are available in dungeons.

Mapper sends touch input to the game. When you browse another floor, the heading names the explored areas on that floor and the footer shows where you are. Closing Mapper preserves the viewed floor, zoom and pan. An amber minimap title means you are viewing another floor. Use Center to return to your floor without changing the zoom.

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

## Window size and internal rendering

On the pause screen choose **Window size** for a 720p, 1080p, 1440p or 2160p window on the next launch. Auto keeps the default 1280-pixel width. Fullscreen follows the display. **3D resolution** independently scales the 400 × 240 game rendering from 1× through 9×. Higher settings require more GPU memory and can reduce frame rate. The renderer may cap the requested scale. Check the actual scale at startup.

Launch overrides include `--resolution 6 --output-height 1440`. Use 2× on Steam Deck to start.
