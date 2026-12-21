#!/usr/bin/env python3
"""Build the two IV example packages from the pinned shared scripts."""
import argparse
from pathlib import Path
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("output", type=Path)
out = parser.parse_args().output
out.mkdir(parents=True, exist_ok=True)
for name in ("payout", "training"):
    spec = root / name / "mod.toml"
    manifest = tomllib.loads(spec.read_text(encoding="utf-8"))
    with ZipFile(out / (name + ".zip"), "w", compression=ZIP_DEFLATED) as archive:
        archive.write(spec, "mod.toml")
        for event in ("battle_reward", "battle_experience", "skill_cost"):
            if event in manifest:
                script = manifest[event]
                archive.write(root.parents[1] / "engine/examples/mods" / name / script, script)
