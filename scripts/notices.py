"""Collect locally installed dependency licenses after npm ci and cargo fetch."""
import json
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[1]
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--offline", "--locked", "--manifest-path",
    "src-tauri/Cargo.toml", "--format-version", "1",
    "--filter-platform", "x86_64-pc-windows-msvc"
], cwd=root))
parts = ["AXIOM · Third-party components (includes build and test dependencies)\n"]


def add(name, version, license_id, folder):
    parts.append(f"\n{name} {version} · {license_id}\n")
    for file in sorted(folder.iterdir()):
        if file.is_file() and re.match(
            r"^(license|licence|notice|copying|copyright|ofl|thirdpartynotices)([-. _]|$)", file.name, re.I
        ):
            parts.append(file.name + "\n" + file.read_text("utf-8", errors="replace") + "\n")


for package in metadata["packages"]:
    if package["source"]:
        add(package["name"], package["version"], package["license"], Path(package["manifest_path"]).parent)

lock = json.loads((root / "package-lock.json").read_bytes())
for path, package in lock["packages"].items():
    if not path or package.get("dev") or not (root / path).is_dir():
        continue
    add(path.split("node_modules/")[-1], package["version"], package.get("license"), root / path)
(root / "THIRD_PARTY_NOTICES.txt").write_text("\n".join(parts), encoding="utf-8")
