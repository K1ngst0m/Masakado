#!/usr/bin/env python3
"""Package the host executable, launcher manifest, documentation and license notices."""
import argparse
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "engine/scripts"))
import linux_package
from package_common import notices, checksum

VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]


def achievement_licenses():
    sdk = ROOT / "vendor/recomp-achievements"
    for part in (".", "third_party/cjson", "third_party/rcheevos"):
        yield f"Recomp Achievements {part}"
        yield (sdk / part / "LICENSE").read_text(encoding="utf-8")


def manifest(tree, program):
    data = json.loads((ROOT / "recomplauncher.json").read_text())
    for step in ("start", "prepare"):
        data[step]["program"] = [program]
    (tree / "recomplauncher.json").write_text(json.dumps(data, indent=2) + "\n")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("platform", choices=("linux", "windows"))
    p.add_argument("binary", type=Path)
    p.add_argument("--appimage", action="store_true")
    p.add_argument("--arm64", action="store_true", help="Package an ARM64 Linux binary")
    p.add_argument("--uruntime", type=Path,
                   help="build the release AppImage with uruntime-appimage-squashfs-lite-x86_64 v0.8.5")
    p.add_argument("--out", type=Path, default=ROOT / "dist")
    args = p.parse_args()
    win = args.platform == "windows"
    if args.uruntime:
        args.appimage = True
    if win and args.appimage:
        p.error("AppImage requires the Linux build")
    linux = linux_package.target(p, args)
    if win:
        with args.binary.open("rb") as stream:
            if stream.read(2) != b"MZ":
                p.error("Unexpected executable format")
    target, suffix = linux or ("x86_64-pc-windows-gnu", "Windows-x64")
    stem = f"Masakado-{VERSION}-{suffix}"
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        tree = Path(tmp) / stem
        tree.mkdir()
        exe = tree / ("masakado.exe" if win else "masakado")
        shutil.copy2(args.binary, exe)
        exe.chmod(0o755)
        if args.arm64:
            linux_package.strip_debug(exe, True)
        # The screenshot gallery lives in the repository, outside the game archives.
        readme = (ROOT / "README.md").read_text()
        readme = "# Masakado" + readme[readme.index("\n"):]
        # GitHub renders attachment URLs as an inline player only on the site.
        readme = re.sub(
            r"^https://github\.com/user-attachments/assets/[a-f0-9-]+$",
            "[Watch the teaser](https://github.com/K1ngst0m/Masakado#masakado)",
            readme, flags=re.MULTILINE,
        )
        first, gallery = readme.split("## Showcase", 1)
        gallery, rest = gallery.split("## Getting started", 1)
        readme = first + "[View screenshots](https://github.com/K1ngst0m/Masakado#showcase)\n\n## Getting started" + rest
        (tree / "README.md").write_text(readme, encoding="utf-8")
        for doc in ("LICENSE", "engine/vendor/LICENSE-zakuro",
                    "engine/vendor/LICENSE-uprising", "assets/OFL.txt"):
            shutil.copyfile(ROOT / doc, tree / Path(doc).name)
        if win:
            shutil.copyfile(ROOT / "engine/vendor/LICENSE-winpthreads", tree / "LICENSE-winpthreads")
        docs = tree / "docs"
        docs.mkdir()
        for doc in ("controls.md", "diagnostics.md", "mods.md"):
            shutil.copyfile(ROOT / "docs" / doc, docs / doc)
        notices(ROOT, tree, target, ("Noto Sans SemiBold", (ROOT / "assets/OFL.txt").read_text(), *achievement_licenses()))
        shutil.copyfile(ROOT / "achievements.json", tree / "achievements.json")
        manifest(tree, exe.name)
        if not win:
            for icon in ("masakado.svg", "masakado.png"):
                shutil.copyfile(ROOT / "scripts" / icon, tree / icon)
        if win:
            bundle = out / (stem + ".zip")
            with zipfile.ZipFile(bundle, "w", compression=zipfile.ZIP_DEFLATED) as z:
                for child in sorted(tree.rglob("*")):
                    if child.is_file():
                        z.write(child, child.relative_to(tree))
        else:
            bundle = linux_package.archive(out, tree)
        checksum(bundle)
        if args.appimage:
            image = out / "Masakado-x86_64.AppImage"
            manifest(tree, image.name)
            (tree / "AppRun").symlink_to(exe.name)
            (tree / ".DirIcon").symlink_to("masakado.png")
            (tree / "masakado.desktop").write_text(
                "[Desktop Entry]\nType=Application\nName=Masakado\nExec=masakado\n"
                "Icon=masakado\nCategories=Game;RolePlaying;\nTerminal=false\n")
            if args.uruntime:
                linux_package.deck_appimage(tree, image, args.uruntime)
            else:
                subprocess.run(["appimagetool", "--no-appstream", tree, image],
                               check=True, env=dict(os.environ, ARCH="x86_64"))
            checksum(image)


if __name__ == "__main__":
    main()
