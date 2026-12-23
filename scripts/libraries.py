"""libraries.py: prints the Rust libraries built into the app with their licence texts, for LIBRARIES.txt in the app."""
import json
import subprocess
import sys
from pathlib import Path

TARGET = sys.argv[1] if len(sys.argv) > 1 else "aarch64-apple-darwin"
NAMES = ("LICENSE", "LICENCE", "COPYING", "UNLICENSE", "NOTICE")


def cargo(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


tree = cargo("tree", "--locked", "--target", TARGET, "-e", "normal", "--prefix", "none", "-f", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
packages = [p for p in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]
            if (p["name"], "v" + p["version"]) in used and p["source"]]
assert len(packages) > 50, "cargo tree and cargo metadata don't match"

texts, without = {}, []
for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
    name = f'{p["name"]} {p["version"]}'
    files = [f for f in sorted(Path(p["manifest_path"]).parent.iterdir())
             if f.is_file() and f.name.upper().startswith(NAMES)]
    for f in files:
        texts.setdefault(f.read_text(errors="replace").strip(), []).append(name)
    if not files:
        without.append(f'{name}: {p["license"]}, {p["repository"]}, by {", ".join(p["authors"]) or "its contributors"}')

print("The Rust libraries built into BosBooks Utilities, and their licences.\n")
print("Slint is used under the Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0.")
print("Where a library offers a choice between the MIT License and another licence, it is used under the MIT License.\n")
if without:
    print("These come without a licence file of their own. The texts of the licences they name are below.\n")
    print("\n".join(without))
for text, names in texts.items():
    print("\n" + "=" * 80 + "\n" + ", ".join(names) + "\n" + "=" * 80 + "\n\n" + text)
