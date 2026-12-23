# Masakado mods

Use **F6 / L3 → Mods** during play. Save before restarting. Each profile has its own settings, packages and saves.

## Installing and changing mods

RecompLauncher Easy Setup accepts your USA game, an optional Undub archive, PlayStation prompts, an API 1 mod ZIP and a texture ZIP or folder. Payout and Training are optional examples. Under **Startup**, choose **Manage mods** to review packages before playing or **Safe mode** to bypass overrides for one session. Return to **Play** for normal startup.

Open **Mod packages → Manage mods → Browse with controller** to pick a ZIP. A matching ID updates its installed copy. **Uninstall mod** removes a managed package. Review pending changes and choose **Apply and restart**. If two packages conflict, your previous setup stays in place. Switch one off and retry. For a missing dependency, enable it first. In **Manage mods → Change load order**, select the required package and move it above the one that needs it.

You can also choose **Install mod** or run these commands with the game closed.

```sh
./masakado --install-mod undub.7z --install-mod playstation_buttons_normal_d3260.zip
./masakado --install-mod translation.zip
./masakado --install-mod "SMTIV HD 3.1.zip"
./masakado --game game.3ds --manage-mods
./masakado --game game.3ds --safe-mode
```

Add `--data DIR` to every command for a portable profile. Packages in a manually maintained profile keep their own directories. A failed startup offers a chance to correct the selection or start without mods.

## Languages

| Setting | Launch option | Source |
| --- | --- | --- |
| PC interface | `--ui-locale en`, `ja` or `zh-Hans` | Built-in host labels and menu font |
| Game text | `--text-locale CODE` | USA English or a matching translation pack |
| Voice | `--voice en` or `ja` | USA game or Undub audio |
| Movies | `--movies auto`, `en` or `ja` | Follow voices or choose a cutscene language |

Available text codes are `en`, `ja`, `zh-Hans`, `ko`, `fr`, `de`, `es`, `it`, `pt-BR` and `ru`. Game artwork, names and text outside a translation's coverage can remain in English. Japanese audio and movies use files supplied by the Undub patch. Missing files fall back to the USA game. Changing languages can change dialogue timing, so recorded input may diverge.

## Textures

HD textures start **off**. Enable them while applying a pack, turn on the master switch later, or use `--hd` for one launch. Use `--no-hd` to bypass the library. Choose **Texture Packs** to add a pack from a ZIP or folder, replace it, change categories or remove its installed copy. Keep numbered Google Drive ZIPs together and choose one part. Files must use Citra/Azahar PNG names or mappings in `pack.json`. The IV title ID is `00040000000E5C00`.

Only one managed pack is active at a time. With HD enabled and no active pack, Masakado looks in `mods/00040000000E5C00/textures` and falls back to the legacy HD installation. Install a legacy archive again through Texture Packs to get category switches. The importer skips the optional **Digital Haze Filter Removal** directory in 3.1. **Load on first draw** waits for the replacement to decode. Turning this off can briefly show original artwork.

Button icons are an independent overlay. Use `--buttons default`, `normal` or `flipped`. Only the selected PlayStation layout overrides matching texture keys.

## Authoring an API 1 package

Masakado and Dagda share the manifest reader, installer, language and font tools, Rhai engine, patch merger and texture library. Game revisions, resource paths and hook addresses are title-specific. An IV ZIP contains one `mod.toml` plus its referenced files. All paths are relative to that manifest and use forward slashes.

```toml
api = 1
id = "bonus"
version = "1.0.0"
code_sha256 = "1f98884fe997af22e032a14c51a46c872b05b0e079a0f29e307b0e059cfaa558"
battle_reward = "bonus.rhai"

[ui]
"Attack" = "Strike"
```

For `bonus.rhai`, try `if original <= maximum - 100 { original + 100 } else { maximum }`. Scripts return an integer and receive `original`, `minimum` and `maximum`. Each rule also has an event-specific variable.

| Field | Variable | When it runs |
| --- | --- | --- |
| `battle_reward` | `settlement` | Battle result Macca before the balance animation |
| `battle_experience` | `defeat` | Experience from each defeated enemy |
| `skill_cost` | `skill` | Positive MP costs and their previews |

Use one rule per event. A script is limited to 32 KiB and 20,000 operations per evaluation. In a source checkout, run `python3 examples/mods/pack.py dist/examples` to build the two IV examples from the shared scripts.

For direct development, put `bonus/mod.toml` and `bonus/bonus.rhai` beside a `profile.toml` containing the following.

```toml
packages = ["bonus"]

[textures]
exclude = ["Backgrounds"]
prewarm = true
```

Use `./masakado --game game.3ds --data test --profile profile.toml --verify` to validate, then omit `--verify` to play. An explicit profile selects its own list. The default profile in your data directory also loads installed packages. Use `requires`, `conflicts` and `overrides` arrays of package IDs to declare dependencies, exclusions and permitted replacements. Required packages go first.

- **Translation** — `[language]` takes `locale` and `directory` for a RomFS mirror. Keep the original message IDs and table layouts. For individual edits, use `[[messages]]` with `file`, numeric `id`, `from` and `to`. A whole-file replacement and an individual edit cannot target the same file.
- **Fonts** — One `[font]` per profile may specify a font `file` and a unique, ordered `alphabet` of up to 6,355 non-ASCII characters. Keep the mapping stable. The loader generates IV Rodin and GMaru glyphs and shares the mapping with the single-screen interface.
- **Resources** — `[files]` maps RomFS paths to package files. `[models]` maps compatible model paths to other models in the game. Dagda's SDDS4G archive edits are specific to Apocalypse.
- **Code** — The top-level `code_patch` names an IPS, IPS32 or BPS patch against the original decompressed executable. The output size must stay fixed. Overlapping edits are rejected. Only install trusted code and keep a separate save backup.

A loaded profile records active packages, file owners and language choices in `loaded-mods.json`. Checks and trial loads leave the live receipt alone. For reproducible replay tests, specify language, HD and button options explicitly and use a fresh copy of the save tree.
