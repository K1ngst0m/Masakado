# <img src="scripts/masakado.svg" width="40" height="40" alt=""> Masakado

> 💬 **Single-screen UI feedback**
>
> Adapting the 3DS layouts and controls to a single screen takes a lot of work. With limited time, I’ve been able to polish some screens more than others. A few are still basic while I look for a better approach.
>
> If something looks off or feels awkward to use, please [open an issue](https://github.com/K1ngst0m/Masakado/issues/new?template=ui-ux.yml). Design ideas are welcome too. Your feedback helps me refine the UI.

Native PC port of *Shin Megami Tensei IV* (真・女神転生IV) for Linux, Steam Deck and Windows.

https://github.com/user-attachments/assets/20f82ba8-b629-4dd1-b60a-d34fb0ec13e3

*The teaser uses the optional SMTIV HD 3.1 pack. [HD textures](#optional-mods) are off by default.*

[Download Masakado](https://github.com/K1ngst0m/Masakado/releases/latest) · [Controls and save backups](docs/controls.md) · [Report a problem](https://github.com/K1ngst0m/Masakado/issues)

Masakado brings exploration, battles, negotiation and demon fusion onto one widescreen display. It shares [Mido](https://github.com/K1ngst0m/Mido) with [Dagda](https://github.com/K1ngst0m/Dagda), with a separate interface and game profile for *Shin Megami Tensei IV*.

> **Bring your own game.** You need a decrypted USA copy of *Shin Megami Tensei IV* in `.3ds`, `.cci` or `.cia` format. The cartridge product code is `CTR-P-AMXE` and the title ID is `00040000000E5C00`. No game files are included. *Shin Megami Tensei IV: Apocalypse* requires Dagda.

## Features

- **Single-screen interface.** Keep the party, commands, targets and skill costs in view during battle. Review a potential fusion and choose inherited skills alongside its result.
- **Exploration.** Open Mapper from the minimap, pan across discovered paths, change floors and return to your position.
- **Display.** Set **Window size** to Auto, 720p, 1080p, 1440p or 2160p. Choose **Internal resolution** separately, from 1× to 9×. Masakado can lower the scale to fit available video memory. Choose 5:3, 16:10, 16:9 or 21:9 framing. Optional interpolation smooths motion while preserving game speed. **Font Rendering** defaults to **Original**. Choose **Smooth** for softer edges and more even spacing in English menus, with or without HD textures.
- **Controls.** Use a controller, keyboard or mouse. Remap actions in the pause menu and hold the right trigger for button hints.
- **Languages and mods.** Choose English, Japanese or Simplified Chinese menus. Manage translation packs, scripts, button prompts and HD artwork from the pause menu.
- **Saves.** Back up the entire profile’s game saves, browse both slot previews and restore from the pause menu.

## Showcase

Single-screen captures from the recorded playthrough during development.

| ![Kabuki-cho at night](media/screenshots/kabuki-cho.webp)<br>Kabuki-cho at night | ![Choosing a spell](media/screenshots/battle.webp)<br>Choosing a spell | ![Demon negotiation](media/screenshots/negotiation.webp)<br>Demon negotiation |
| :---: | :---: | :---: |
| ![Aquila Statue Plaza](media/screenshots/mikado.webp)<br>Aquila Statue Plaza | ![Inside Naraku](media/screenshots/naraku.webp)<br>Inside Naraku | ![The observation deck](media/screenshots/observation-deck.webp)<br>The observation deck |
| ![Navigating Akihabara](media/screenshots/akihabara.webp)<br>Navigating Akihabara | ![Exploiting a weakness](media/screenshots/weakness.webp)<br>Exploiting a weakness | ![Battle results](media/screenshots/level-up.webp)<br>Battle results |
| ![Party and stock](media/screenshots/camp.webp)<br>Party and stock | ![Comparing swords](media/screenshots/equipment.webp)<br>Comparing swords | ![Inheriting skills](media/screenshots/fusion.webp)<br>Inheriting skills |

## Getting started

1. Download the build for your platform and extract the archive into a writable folder. Use the AppImage directly on Linux if you prefer.
2. Run `masakado` or `masakado.exe`. Pick your decrypted USA game file. Masakado remembers its location after verification. Keep that file in place.
3. Start a new game. Press **L3** or **F6** to open settings, remap controls or quit. Save in the game before quitting.

### Optional USA update and DLC

In standalone play, open **Mods → Game update** or **Mods → DLC** and choose a decrypted USA CIA. Open the same row to replace or remove a choice. The indicator shows what is running. Save and restart for changes to take effect. Keep the CIA in place. Removing a selection leaves the original file intact.

RecompLauncher uses the files selected during setup, including empty slots. For a single session use `masakado --game "Game.3ds" --update "Update.cia" --dlc "DLC.cia"`. Use `--no-update` or `--no-dlc` to skip an existing selection. Automated replays require explicit files. If a saved file is unavailable, replace it before loading a dependent save.

Once Challenge Quests unlock, open **Quest → Challenge** to find DL entries. The title-screen Add-On Content shop requires online services.

On **Steam Deck**, extract the Linux x64 archive in Desktop Mode. Run `masakado` once to pick your game, then add that same executable to Steam as a non-Steam game. Start with **2× at 16:10**. Leave Proton disabled for the Linux version. To set the shortcut icon, download [masakado.png](https://raw.githubusercontent.com/K1ngst0m/Masakado/main/scripts/masakado.png) and select it in the shortcut’s Properties in Steam.

For the **AppImage**, allow execution in the file properties or run `chmod +x Masakado-x86_64.AppImage`. The release AppImage can start in Steam Game Mode without the system `fusermount` helper. To force extraction, set **Properties → Launch Options** to `APPIMAGE_EXTRACT_AND_RUN=1 %command%`.

To supply the game path directly, run the following from the extracted folder.

```sh
./masakado --game "/path/to/Shin Megami Tensei IV.3ds"
```

The archives include a `recomplauncher.json` manifest. RecompLauncher can check your game during setup, manage its own data directory and edit the display and sound settings.

## Discord Rich Presence

Off by default. Create an application in the [Discord Developer Portal](https://discord.com/developers/applications), then launch with its Application ID in `MASAKADO_DISCORD_APP_ID`. The application's name is what Discord shows as the game.

```sh
MASAKADO_DISCORD_APP_ID=your_application_id ./masakado
```

On Steam for Linux or Steam Deck, set the launch options to `MASAKADO_DISCORD_APP_ID=your_application_id %command%`. On Windows, add `MASAKADO_DISCORD_APP_ID` as a user environment variable, then restart Steam. Your profile shows what you are doing and the area you are in.

## Optional mods

Open **F6 / L3 → Mods**. Save your game before applying changes that restart it.

- **Languages** — Choose the PC interface and game text separately. The USA game includes English text. Other game text requires a community translation. Install the original `undub.7z` for Japanese voices and cutscenes. Movies can follow voices or use their own language.
- **Russian game text** — Keep the USA game as the base. Set **Game text** to **Russian**, then choose **Install mod** and select the original `SMT_IV_RU_v1.0.zip`. Choose **Add to profile** and **Apply and restart**. In RecompLauncher, use **Mod package** and select **Русский (mod)** under **Game text**.
- **HD textures** — Drop a Citra or Azahar ZIP or folder onto the window, or open **Texture Packs**. Choose categories and enable **HD textures** when you’re ready. HD starts off. The importer supports SMT IV HD 1.2 and 3.1.
- **Button prompts** — Use **Install mod** to select a ZIP from the [GameBanana Files section](https://gamebanana.com/mods/651730). Choose `playstation_buttons_normal_d3260.zip` for Circle to confirm or `playstation_buttons_flipped_aff36.zip` for Cross. Switch installed layouts under **Button icons**. Both work without HD textures. Your custom bindings take priority.
- **Mod packages** — Use **Manage mods** to install, update, reorder or remove packages with a controller. **In use** shows what loaded. Choose **Apply and restart** to save changes.

See the [mod guide](docs/mods.md) for profiles, scripts, patches, language files, command-line options and safe mode. Third-party packs are separate downloads.

## Controls

In a 3D area with the Camera command, move the mouse in Free mode or drag with the right button in Classic. Left-click attacks when Attack is available. These controls work in Naraku before you obtain Mapper.


| Action | Steam Deck | Keyboard and mouse |
| --- | --- | --- |
| Move relative to the camera | Left stick | WASD |
| Look around | Right stick | Move mouse |
| Center camera | B | Right-click or Esc |
| Interact | A | E or Enter |
| Attack in the field | Y | Left-click or X |
| Select | D-pad | Arrow keys |
| Confirm / back | A / B | Enter / Esc |
| Hold to fast-forward a cutscene with FFWD | Y | X |
| Camp | X | Y |
| Mapper | Select / View | M |
| Toggle local minimap zoom while exploring | Click right stick (R3) | N |
| Floor up / down | LB / RB | Q / E |
| Hold for button hints | RT | F1 |
| Hold to inspect the touch screen | LT | Tab |
| Settings, backups and quit | Click left stick | F6 |

Hold **Alt** to use the cursor while exploring. Open **F6 or L3 → Camera** to adjust mouse sensitivity, invert Y or switch to Classic right-drag controls. Click the minimap to open Mapper. When a gate prompt covers the minimap, click the location name. Use [the full controls guide](docs/controls.md) for inventory, Mapper and backup operations.

Type directly on the in-game name grid with your keyboard. Backspace deletes a character and Enter confirms.

**Battle layout (source builds).** Skills and items appear over the party portraits by default, with the effect and target below the cards. To move the list and description to the right, set `modern_battle_ui = true` in `settings.toml` before starting the game. This setting only affects battles.

Choose **Display style** in RecompLauncher or set `filter = "lcd"` or `filter = "crt"` in `settings.toml` before starting the game. The default is `"off"`. On Vulkan, `filter_scene` and `filter_actors` default to true and `filter_ui` to false. They apply to recognized game textures. PC menus and separately drawn touch panels stay clear. Set `filter_gain` from 10 to 13 and `sharpness` from 0 to 100.

The game caches decoded UI sheets and generated language fonts under `cache/` in your data directory. You can remove this directory with the game closed. The next launch rebuilds it from your game and enabled mods.

To record a session, use `--data DIR --record NEW_FILE` with a separate copy of your saves. Play back from the same starting saves with `--raw-replay NEW_FILE`. Recording includes the game clock and button inputs, including name entry. Existing files are never overwritten.

## Saves and New Game Plus

Standalone profiles live in `~/.local/share/masakado` on Linux (`$XDG_DATA_HOME/masakado` when set) and `%APPDATA%\\masakado` on Windows. Use `--data DIR` for a separate profile. Keep `user/savedata` and `user/extdata` together when copying a save.

Masakado automatically backs up existing saves at launch. Open **Save backups** in the pause menu to inspect or restore a copy. Restore replaces both slots and ExtData. A backup of the current saves is made first.

Save clear data to the other slot if you want to keep your pre-ending save. After the credits, choose a restart type, finish saving and use **Load Game** to begin the next cycle.

### Recovering from a graphics crash

If the game closes unexpectedly during startup or the opening after naming your character, launch it again. After an interrupted start with shared Vulkan, the next interactive launch tries a separate Vulkan device. If that start also fails, the game can try software rendering. Your saved graphics settings stay unchanged.

To request the separate device directly, set the environment variable `MIDO_RENDERER=upload`. In Steam on Linux, enter `MIDO_RENDERER=upload %command%` in Launch Options. Remove the override to restore automatic selection. As a last resort, `MIDO_RENDERER=software` runs at 1×. Slow systems may skip pictures and stretch or briefly repeat audio while rendering catches up.

### Reporting a problem

To [report a bug](https://github.com/K1ngst0m/Masakado/issues/new?template=bug.yml), capture one run with the same settings and mods.

- **RecompLauncher** — Select **Launch → Diagnostics → On** in game settings, then press **Play**. For a setup failure, tick **Create a setup diagnostic ZIP** during Easy Setup instead.
- **Standalone or Steam** — Add `--diagnose` to your usual launch arguments. For example, use `.\masakado.exe --diagnose` on Windows or `./masakado --diagnose` on Linux.

Reproduce the problem and quit. The diagnostics folder opens automatically on desktop. You can also select **Open Diagnostic Reports** in RecompLauncher or run `--logs` in standalone mode. After a crash, relaunch to find the interrupted run. Turn off Diagnostics or remove the flag when done. The ZIP under **diagnostics** includes local session events, selected technical settings and runtime counters. It excludes raw commands, personal paths, saves and game files. Review it before attaching it to your issue. Nothing is uploaded automatically.

Run `masakado --logs` to open the report folder, even if the game never reaches the title screen. On Windows you can also open `%APPDATA%\Mido\reports\Masakado`. On Linux use `$XDG_DATA_HOME/Mido/reports/Masakado` (normally `~/.local/share/Mido/reports/Masakado`).

The error dialog offers **Open logs** and **Copy report**. For a sudden exit, look for the session at the time of the failure. The next launch marks an unfinished session as `interrupted`. A forced exit can also leave that marker. A failure before the program starts can leave no report.

If you cannot generate a ZIP, describe the problem and include your OS, build and launch method. Reports stay local. The game keeps up to ten recent logs, each limited to 32 KiB. Please keep game files and saves private.

## Playthrough status

The Law route has been played from a new game through the final battle, ending movie, credits and clear-data save in recorded chapters on Linux. Both New Game Plus restart types have been checked on separate copies. The other endings and all optional quests have yet to receive the same coverage.

Busy areas of Tokyo can still drop frames. If you encounter a crash or get stuck, include the build, platform, location, active quest and steps that led there in your issue. Please keep game files and personal saves out of public reports.

## Building from source

Clone with submodules to get the pinned engine. Building requires Rust 1.95 or newer, CMake, a C/C++ toolchain and the SDL3 development dependencies for your platform. Use a Vulkan-capable graphics driver.

```sh
git clone --recurse-submodules https://github.com/K1ngst0m/Masakado.git
cd Masakado
./scripts/build.sh
./target/release/masakado --verify --game "$ROM"
```

For an existing checkout, run `git submodule sync -- engine` followed by `git submodule update --init`. GitHub’s automatic source archives omit the engine submodule.

- `./scripts/build-linux.sh` builds the portable x86-64 executable with Podman and stable Rust against Ubuntu 22.04.
- `./scripts/build-windows.sh` cross-compiles with MinGW-w64, the Rust `x86_64-pc-windows-gnu` target and static winpthreads.
- [Replay and timing diagnostics](docs/diagnostics.md) explains how to compare runs without touching your player profile.

### Linux ARM64 (experimental)

Build on ARM64 Linux with the dependencies in `engine/scripts/linux-packages.txt`. For cross-compilation on Debian or Ubuntu, install the ARM64 versions of the development libraries, `gcc-aarch64-linux-gnu` and `g++-aarch64-linux-gnu`. The output is a Linux tarball.

```sh
rustup target add aarch64-unknown-linux-gnu
./scripts/build-linux-arm64.sh
python3 scripts/package.py linux target/aarch64-unknown-linux-gnu/release/masakado --arm64
```

## Acknowledgments

Masakado builds on [Dagda](https://github.com/K1ngst0m/Dagda), Zakuro and the 3dsrecomp project. The host code is distributed under the [MIT license](LICENSE). The release archives include third-party notices and font licensing. Shin Megami Tensei IV belongs to its respective rights holders.
