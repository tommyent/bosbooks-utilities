"""update-feed.py <BosBooks-Utilities-Windows-X.Y.Z-Setup.exe> <feed to write>

Writes the feed that installed copies of BosBooks Utilities for Windows read (src/updates.rs). Runs on the Mac whose
Keychain holds the update key, after scripts/fetch-tools.sh. Mac and Windows share one release, vX.Y.Z, and its
notes. Publish the Setup file there first, then the feed as
windows-update.json on the gh-pages branch: a feed that names a file nobody can download shows an error to everyone.
"""
import base64
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ACCOUNT = "com.tommyent.freshbos-utilities"
ROOT = Path(__file__).resolve().parents[1]


def tool(name, *args):
    done = subprocess.run([ROOT / "tools/sparkle/bin" / name, "--account", ACCOUNT, "-p", *args], capture_output=True, text=True)
    if done.returncode:
        sys.exit(f"{name}: {(done.stderr or done.stdout).strip()}")
    return base64.b64decode(done.stdout.strip(), validate=True)


def sign(data):
    # A name with no known extension: sign_update writes a warning into .md and .xml files.
    with tempfile.NamedTemporaryFile(suffix=".bin") as file:
        file.write(data)
        file.flush()
        return tool("sign_update", file.name).hex()


if len(sys.argv) != 3:
    sys.exit(__doc__)
setup, out = map(Path, sys.argv[1:])
named = re.fullmatch(r"BosBooks-Utilities-Windows-(\d+\.\d+\.\d+)-Setup\.exe", setup.name)
if not named:
    sys.exit(f"{setup.name} isn't named BosBooks-Utilities-Windows-X.Y.Z-Setup.exe")
key = re.search(r"const KEY: \[u8; 32\] = \[([^\]]+)\]", (ROOT / "src/updates.rs").read_text())[1]
if bytes(int(byte, 16) for byte in re.findall(r"0x(\w\w)", key)) != tool("generate_keys"):
    sys.exit(f"KEY in src/updates.rs is not the public half of the Keychain's {ACCOUNT} key")
version, data = named[1], setup.read_bytes()
# The update window shows plain text: what's new, without the sections about downloading.
notes = (ROOT / f"docs/releases/v{version}.md").read_text().split("\n## ")[0].strip()
notes = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", notes).replace("**", "").replace("`", "")
signed = json.dumps({
    "version": version,
    "url": f"https://github.com/tommyent/bosbooks-utilities/releases/download/v{version}/{setup.name}",
    "size": len(data),
    "notes": re.sub(r"(?m)^- ", "• ", notes),
    "signature": sign(data),
}, ensure_ascii=False)
out.write_text(json.dumps({"signed": signed, "signature": sign(signed.encode())}, indent=2) + "\n")
print(f"{out}: BosBooks Utilities for Windows {version}, {len(data)} bytes")
