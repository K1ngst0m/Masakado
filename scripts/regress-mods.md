# Shared mod regression

Build the original and candidate executables separately. Use a private directory for each game's replay fixture containing an unmodified `user/` copy and `inputs.txt` with the recorded clock. For IV use the 5,250-frame early dungeon route through camp and Bufu. For Apocalypse use a 5,100-frame field route with its own 000400000019A200 cartridge save. The IV fixture needs a 00040000000E5C00 cartridge save.

```sh
python3 scripts/regress-mods.py \
  --iv "$IV_BEFORE" target/release/masakado "$IV_ROM" "$IV_FIXTURE" \
  --iva "$IVA_BEFORE" engine/target/release/dagda "$IVA_ROM" "$IVA_FIXTURE"
```

Run again with `--native --iva-profile engine/examples/mods/training.toml` to compare single-screen presentation and Dagda's original Training behavior. The runner checks progress, unmapped reads, audio, captures, all savedata and extdata files, and whether the source fixture changed. It deletes temporary copies on exit.

For SDL and Vulkan changes use `--desktop` on an isolated display. See [the shared test guide](../engine/scripts/regress-pair.md) for coverage and limits.

## With packages enabled

- Install Payout and Training through Easy Setup. Replay the IV fixture with the same clock and raw HID inputs in both console and single-screen modes. Compare the first eight fields of every `trace.tsv` row, the PCM hash and the entire output user tree. Check the two Bufu casts at frames 3870 and 4440. With Training the cost is 3 MP for both actors. On this fixture Payout shows +100 at 4880, then 442 Macca at 5000.
- Check a clean profile with HD off, a managed texture pack with HD on, then the same pack with portraits disabled. Repeat with both PlayStation overlays. Record selected file count, indexed keys and decoded keys separately. Keep the original input and saves for comparison. Replace a pack with an invalid archive and confirm that both the installed generation and source files survive.
- For a language mirror, verify `loaded-mods.json` and inspect the localized menu and game message without system CJK fonts. Replay a voiced scene with independent voice and movie settings. Compare movie frames while holding movie language fixed. Voice timing can change the subsequent guest state.
- Verify equivalent fixed-size IPS and BPS test edits against each original executable. Compare the patched hashes within each game. Overlapping edits and a ZIP from the wrong game must fail. Recheck safe mode against the unmodified console run.
- In RecompLauncher, check the wrong-game prompt, then install with optional files. Toggle the interface and texture settings, launch twice and check a backup restore. In standalone mode check the package recovery dialog and cancel a pending selection before applying it.
