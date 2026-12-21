#!/usr/bin/env python3
"""Compare both games on isolated copies of private replay fixtures."""

import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def tree(path):
    if not path.is_dir():
        raise RuntimeError(f"Missing directory {path}")
    return {str(p.relative_to(path)): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in sorted(path.rglob("*")) if p.is_file()}


def run(game, binary, rom, fixture, frames, shots, dest, flags):
    dest.mkdir()
    shutil.copytree(fixture / "user", dest / "user")
    args = [binary, "--game", rom, "--data", dest, "--resolution", "2",
            "--aspect", "16:10", "--raw-replay", fixture / "inputs.txt",
            "--frames", str(frames), "--trace", "--headless", "--dump", shots, *flags]
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, errors="replace")
    if result.returncode:
        raise RuntimeError(result.stdout[-1500:])
    counters = dict(re.findall(r"(\w+)=(\w+)", result.stdout))
    if counters.get("completed") != str(frames) or counters.get("unmapped") != "0":
        raise RuntimeError(result.stdout[-900:])
    captures = tree(dest / "captures")
    prefixes = ("top", "bottom") if "--console" in flags else ("screen",)
    for tick in shots.split(","):
        for name in prefixes:
            if f"{name}-{tick}.ppm" not in captures:
                raise RuntimeError(f"Missing {name} capture at {tick}")
    checks = {"screens": captures, "saves": tree(dest / "user")}
    if game == "iv":
        checks["audio"] = counters["pcm_sha256"]
        checks["direct"] = counters["direct"]
        checks["interpreted"] = counters["interpreted"]
        files = ["trace.tsv"]
    else:
        checks["direct"] = counters["direct_instructions"]
        files = ["state.jsonl", "audio.tsv"]
    for name in files:
        data = (dest / name).read_bytes()
        if not data:
            raise RuntimeError(f"Empty {name}")
        checks[name] = hashlib.sha256(data).hexdigest()
    return checks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for game in ("iv", "iva"):
        parser.add_argument(f"--{game}", nargs=4, metavar=("BEFORE", "AFTER", "GAME", "FIXTURE"),
                            type=Path, required=True, help="Fixture contains inputs.txt and user/")
    parser.add_argument("--native", action="store_true", help="Compare single-screen runs")
    parser.add_argument("--iva-profile", type=Path, help="Use a shared manual Dagda profile")
    args = parser.parse_args()
    for game, frames, shots in (("iv", 5250, "1960,3340,5250"), ("iva", 5100, "1700,3600,4880")):
        old, new, rom, fixture = [p.resolve(strict=True) for p in getattr(args, game)]
        flags = [] if args.native else ["--console"]
        if game == "iva" and args.iva_profile:
            flags += ["--profile", args.iva_profile.resolve(strict=True)]
        original = tree(fixture / "user")
        with tempfile.TemporaryDirectory() as tmp:
            runs = [run(game, exe, rom, fixture, frames, shots, Path(tmp) / tag, flags)
                    for tag, exe in (("before", old), ("after", new))]
        if tree(fixture / "user") != original:
            raise RuntimeError(f"{game} fixture changed")
        changed = [k for k in runs[0] if runs[0][k] != runs[1][k]]
        if changed:
            raise RuntimeError(f"{game} differs in {changed}")
        print(game, frames, "frames passed", ", ".join(runs[0]))


if __name__ == "__main__":
    main()
