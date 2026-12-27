#!/usr/bin/env python3
"""Package the host executable, launcher manifest, documentation and license notices."""
import argparse
import hashlib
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

VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]


# https://github.com/VHSgunzo/uruntime/releases/download/v0.8.5/uruntime-appimage-squashfs-lite-x86_64
URUNTIME_SHA256 = "95fcae18298788ee08e8fc29c4e33ac85dcd2b01fb631dda33d60b8ab8e5b4a5"


def deck_appimage(tree, image, runtime):
    """The Steam Linux Runtime may not provide fusermount."""
    stub = runtime.read_bytes()
    if hashlib.sha256(stub).hexdigest() != URUNTIME_SHA256:
        raise ValueError("Expected uruntime-appimage-squashfs-lite-x86_64 v0.8.5")
    shutil.copyfile(ROOT / "scripts/LICENSE-uruntime", tree / "LICENSE-uruntime")
    payload = tree.parent / "root.squashfs"
    subprocess.run(["mksquashfs", tree, payload, "-all-root", "-noappend", "-comp", "gzip"],
                   check=True)
    staged = tree.parent / image.name
    with staged.open("wb") as out, payload.open("rb") as src:
        out.write(stub)
        shutil.copyfileobj(src, out)
    staged.chmod(0o755)
    staged.replace(image)


def notices(tree, target):
    cargo = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target, "--features", "bundled-sdl"
    ], cwd=ROOT))
    with (tree / "NOTICES.txt").open("w", encoding="utf-8") as out:
        print((ROOT / "engine/vendor/zakuro-gpu/shaders/NOTICES.txt").read_text(), file=out)
        print("Noto Sans SemiBold", file=out)
        print((ROOT / "engine/vendor/LICENSE-menu-font").read_text(), file=out)
        print((ROOT / "assets/OFL.txt").read_text(), file=out)
        for pkg in sorted(cargo["packages"], key=lambda p: (p["name"], p["version"])):
            if not pkg["source"]:
                continue
            print(pkg["name"], pkg["version"], pkg["license"] or "", file=out)
            if pkg["source"].startswith("registry+"):
                print(f"https://crates.io/api/v1/crates/{pkg['name']}/{pkg['version']}/download", file=out)
            home = Path(pkg["manifest_path"]).parent
            for file in sorted(home.iterdir()):
                if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
                    print(file.name, file.read_text(errors="replace"), file=out)
            if pkg["name"] == "sdl3-src":
                print((home / "SDL/LICENSE.txt").read_text(), file=out)


def checksum(path):
    with path.open("rb") as stream:
        sha = hashlib.file_digest(stream, "sha256").hexdigest()
    line = f"{sha}  {path.name}\n"
    path.with_suffix(path.suffix + ".sha256").write_text(line)
    print(line, end="")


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
        notices(tree, target)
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
                deck_appimage(tree, image, args.uruntime)
            else:
                subprocess.run(["appimagetool", "--no-appstream", tree, image],
                               check=True, env=dict(os.environ, ARCH="x86_64"))
            checksum(image)


if __name__ == "__main__":
    main()
