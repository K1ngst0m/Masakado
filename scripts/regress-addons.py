#!/usr/bin/env python3
"""Run the private White Samurai delivery and fresh-load tapes with real USA files."""

import argparse
import os
from pathlib import Path
import runpy
import shutil
import struct
import subprocess
import tempfile

pair = runpy.run_path(str(Path(__file__).resolve().parents[1] / "engine/scripts/regress-pair.py"))
slot = "savedata/00040000000E5C00/sdds4game2.sav"


def check_slot(user, expected):
    data = (user / slot).read_bytes()

    def half(offset):
        return struct.unpack_from("<H", data, 128 + offset)[0]

    # Life Stones, White Samurai owned, equipped helmet, delivery complete.
    actual = (half(0x9966), half(0x9962 + 2 * 378), half(0x96), bool(half(0xBBA4 + 4 * 361) & 8))
    if actual != expected:
        raise ValueError(f"Unexpected slot 2 in {user}: {actual}, expected {expected}")


def replay(args, source, output, flags, frames, pages):
    result = pair["run"]("iv", args.binary, args.game, source, frames,
                         ",".join(map(str, pages)), output, flags, False)
    rows = (output / "trace.tsv").read_text().splitlines()[1:]
    for frame, expected in pages.items():
        actual = rows[frame - 1].split("\t")[9:11]
        if actual != expected:
            raise RuntimeError(f"Frame {frame}: {actual}, expected {expected}")
    result["progress"] = [row.split("\t")[:8] for row in rows]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "game", "update", "dlc", "fixture"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    for key in ("MASAKADO_SCENE_LOAD", "MASAKADO_SCENE_SAVE", "RL_SESSION", "RECOMPLAUNCHER_DATA"):
        os.environ.pop(key, None)
    flags = ["--update", args.update, "--dlc", args.dlc]
    pair["validate_fixture"]("iv", args.fixture)
    initial = pair["tree"](args.fixture / "user")
    check_slot(args.fixture / "user", (15, 0, 420, False))
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        setup = subprocess.run([args.binary, "--prepare", "--data", root / "setup",
                                "--game", args.game, *flags], check=True, stdout=subprocess.PIPE, text=True)
        print(setup.stdout, end="")
        receipt = dict(field.split("=", 1) for field in setup.stdout.split() if "=" in field)
        if receipt["update_code_sha256"] == receipt["code_sha256"] or receipt["contents"] != "18":
            raise ValueError("Expected the revised USA executable and the complete DLC set")
        for mode in ("native", "console"):
            save = root / mode
            first = replay(args, args.fixture, save, flags, 15030, {
                3190: ["challenges", "14"], 6630: ["challenges", "3"], 12680: ["equipment", "0"]})
            check_slot(save / "user", (5, 1, 378, True))
            shutil.copyfile(args.fixture / "readback.txt", save / "inputs.txt")
            second = replay(args, save, root / (mode + "-load"), flags, 5130, {
                3350: ["challenges", "17"], 5080: ["equipment", "0"]})
            if first["saves"] != second["saves"]:
                raise RuntimeError("Cold load changed the user tree")
            if mode == "native":
                reference = first, second
                flags.append("--console")
            else:
                for a, b in zip(reference, (first, second)):
                    for key in ("progress", "audio", "saves"):
                        if a[key] != b[key]:
                            raise RuntimeError(f"Single-screen and console disagree on {key}")
    if initial != pair["tree"](args.fixture / "user"):
        raise RuntimeError("Source saves changed")
    print("White Samurai delivery, equipment, save and cold load passed")


if __name__ == "__main__":
    main()
