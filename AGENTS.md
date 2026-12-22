# Masakado and Dagda

Reuse first, with game quality taking priority. This is the SMT IV frontend. `engine/` pins Dagda, which also builds SMT IV Apocalypse. Read [the shared development rules](engine/AGENTS.md) and check the current gitlink before changing platform code. Initialize the pinned submodule if missing.

- Look for the existing mechanism in `engine/vendor/dagda-host`, Zakuro and `engine/scripts` first. Trace both callers. Fix shared problems once on Dagda main and update the engine pin here. Keep shared fixes in a reachable Dagda commit. Never leave them solely in a dirty submodule or a game-specific copy.
- Keep IV addresses, asset choices, two-slot save interpretation, control mapping and screen composition here. Let IV and Apocalypse choose different defaults or implementations where the shared path harms gameplay, artwork, accuracy, latency or stability. Explain the observed difference and retain a focused check. A small local implementation is appropriate when the two games have different requirements.
- For shared changes, compare each game to its own baseline per [the paired checks](engine/scripts/regress-pair.md). The original command in [the mod checks](scripts/regress-mods.md) also works. Choose normal SDL, live controller or real-device tests for paths that headless replay skips.
- Stage the exact tested engine commit. When publication is authorized, check it is available on Dagda main before publishing this repository. Separate local testing from release claims.
