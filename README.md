# <img src="scripts/masakado.svg" width="40" height="40" alt=""> Masakado

> 🚧 **WIP** — Single-screen adaptation and performance optimization are ongoing.

Native PC port of *Shin Megami Tensei IV* (真・女神転生IV) for Linux, Steam Deck and Windows.

https://github.com/user-attachments/assets/20f82ba8-b629-4dd1-b60a-d34fb0ec13e3

*The teaser uses HD 3.1 textures from a development build. This preview supports [HD 1.2 and three other optional mods](#optional-mods).*

[Download the preview](https://github.com/K1ngst0m/Masakado/releases) · [Controls and save backups](docs/controls.md) · [Report a problem](https://github.com/K1ngst0m/Masakado/issues)

Masakado brings exploration, battles, negotiation and demon fusion onto one widescreen display. It shares the Rust and Vulkan engine used by [Dagda](https://github.com/K1ngst0m/Dagda), with a separate interface and game profile for *Shin Megami Tensei IV*.

> **Bring your own game.** You need a decrypted USA cartridge dump of *Shin Megami Tensei IV* in `.3ds` or `.cci` format. The product code is `CTR-P-AMXE` and the title ID is `00040000000E5C00`. No game files are included. *Shin Megami Tensei IV: Apocalypse* requires Dagda.

## Features

- **Single-screen interface.** Keep the party, commands, targets and skill costs in view during battle. Review a potential fusion and choose inherited skills alongside its result.
- **Exploration.** Open Mapper from the minimap, pan across discovered paths, change floors and return to your position.
- **Display.** Choose 1× through 4× internal resolution and 5:3, 16:10, 16:9 or 21:9 framing. Optional interpolation smooths motion while preserving game speed.
- **Controls.** Use a controller, keyboard or mouse. Remap actions in the pause menu and hold the right trigger for button hints.
- **Optional mods.** Switch to Japanese voices, install HD textures or choose PlayStation button prompts from the pause menu.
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

On **Steam Deck**, extract the Linux x64 archive in Desktop Mode. Run `masakado` once to pick your game, then add that same executable to Steam as a non-Steam game. Start with **2× at 16:10**. Leave Proton disabled for the Linux version. To set the shortcut icon, download [masakado.png](https://raw.githubusercontent.com/K1ngst0m/Masakado/main/scripts/masakado.png) and select it in the shortcut’s Properties in Steam.

For the **AppImage**, allow execution in the file properties or run `chmod +x Masakado-x86_64.AppImage`. If your distribution cannot mount AppImages, use the Linux archive.

To supply the game path directly, run the following from the extracted folder.

```sh
./masakado --game "/path/to/Shin Megami Tensei IV.3ds"
```

The archives include a `recomplauncher.json` manifest. RecompLauncher can check your game during setup, manage its own data directory and edit the display and sound settings.

## Optional mods

Open **F6 / L3 → Mods → Install mod**. Choose one original archive at a time. Resume to save your choices, then restart Masakado. Use the same menu to switch back to English, turn off HD textures or restore the default buttons. Each profile keeps its own selection.

| Archive | What changes |
| --- | --- |
| `undub.7z` | Japanese voices and the movies supplied by the patch. Text stays in English. Files absent from the patch use the original game data. |
| `smt_iv_hd_12.zip` | Higher-resolution artwork in the game and the single-screen interface. The pack does not remaster video. |
| `playstation_buttons_normal_d3260.zip` | PlayStation icons with Circle to confirm and Cross to go back. |
| `playstation_buttons_flipped_aff36.zip` | PlayStation icons with Cross to confirm and Circle to go back. |

The two button packs can both be installed. Choose one at a time, with or without HD textures. Its icons take priority. Custom bindings remain in effect. Masakado checks the contents of these four archive versions before installation. Keep the original archives intact. No mod files are included.

To install from a terminal, close the game first. The last installed button pack becomes active.

```sh
./masakado --install-mod undub.7z --install-mod smt_iv_hd_12.zip
./masakado --install-mod playstation_buttons_normal_d3260.zip
```

Use `--data DIR` to target a specific profile. For one launch, combine `--game FILE` with `--voice en|ja`, `--hd` or `--no-hd`, and `--buttons default|normal|flipped`. Automated replays and console runs require explicit mod flags. Voice timing can change the outcome of a recorded input sequence.

## Controls

| Action | Steam Deck | Keyboard |
| --- | --- | --- |
| Move | Left stick | WASD |
| Turn dungeon camera | Right stick or LB / RB | Q / E |
| Select | D-pad | Arrow keys |
| Confirm / back | A / B | Enter / Esc |
| Hold to fast-forward a cutscene with FFWD | Y | X |
| Camp | X | Y |
| Mapper | Click right stick | M |
| Floor up / down | LB / RB | Q / E |
| Hold for button hints | RT | F1 |
| Hold to inspect the touch screen | LT | Tab |
| Settings, backups and quit | Click left stick | F6 |

You can also click the minimap to open Mapper. When a gate prompt covers the minimap, click the location name. Use [the full controls guide](docs/controls.md) for inventory, Mapper and backup operations.

## Saves and New Game Plus

Standalone profiles live in `~/.local/share/masakado` on Linux (`$XDG_DATA_HOME/masakado` when set) and `%APPDATA%\\masakado` on Windows. Use `--data DIR` for a separate profile. Keep `user/savedata` and `user/extdata` together when copying a save.

Masakado automatically backs up existing saves at launch. Open **Save backups** in the pause menu to inspect or restore a copy. Restore replaces both slots and ExtData. A backup of the current saves is made first.

Save clear data to the other slot if you want to keep your pre-ending save. After the credits, choose a restart type, finish saving and use **Load Game** to begin the next cycle.

## Playthrough status

The Law route has been played from a new game through the final battle, ending movie, credits and clear-data save in recorded chapters on Linux. Both New Game Plus restart types have been checked on separate copies. The other endings and all optional quests have yet to receive the same coverage.

This is an early preview. Heavy areas of Tokyo can still miss frames. If you encounter a crash or get stuck, include the build, platform, location, active quest and steps that led there in your issue. Please keep game files and personal saves out of public reports.

## Building from source

Clone with submodules to get the pinned engine. Building requires Rust 1.95 or newer, CMake, a C/C++ toolchain and the SDL3 development dependencies for your platform. Use a Vulkan-capable graphics driver.

```sh
git clone --recurse-submodules https://github.com/K1ngst0m/Masakado.git
cd Masakado
./scripts/build.sh
./target/release/masakado --verify --game "$ROM"
```

For an existing checkout, run `git submodule update --init` first. GitHub’s automatic source archives omit the engine submodule.

- `./scripts/build-linux.sh` builds the portable x86-64 executable with Podman and stable Rust against Ubuntu 22.04.
- `./scripts/build-windows.sh` cross-compiles with MinGW-w64, the Rust `x86_64-pc-windows-gnu` target and static winpthreads.
- [Replay and timing diagnostics](docs/diagnostics.md) explains how to compare runs without touching your player profile.

## Acknowledgments

Masakado builds on [Dagda](https://github.com/K1ngst0m/Dagda), Zakuro and the 3dsrecomp project. The host code is distributed under the [MIT license](LICENSE). The release archives include third-party notices and font licensing. Shin Megami Tensei IV belongs to its respective rights holders.
