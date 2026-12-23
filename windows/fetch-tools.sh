#!/bin/sh
# Fills tools/windows with what goes beside the Windows program: Git, Node and pnpm, each checked against the
# checksum its makers publish, and the licences. Runs on a Mac or in Git Bash; needs Rust and Python 3.
# To move to a new version, change its lines here and in windows/NOTICES.txt.
#   Git: github.com/git-for-windows/git, MinGit, the small Git made for including in other apps
#   Node: nodejs.org/dist/<version>/SHASUMS256.txt, a version BosBooks's package.json allows
#   pnpm: github.com/pnpm/pnpm, the version in BosBooks's package.json, so it needn't fetch another
set -eu
cd "$(dirname "$0")/.."

get() { # get <url> <sha256>
    file="tools/downloads/$(basename "$1")"
    [ -f "$file" ] || curl -fsSL --retry 2 --remove-on-error -o "$file" "$1"
    echo "$2  $file" | shasum -a 256 -c - >&2
    echo "$file"
}

mkdir -p tools/downloads tools/windows/git tools/windows/node tools/windows/pnpm
git=$(get https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip \
    e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28)
node=$(get https://nodejs.org/dist/v26.15.1/node-v26.15.1-win-x64.zip \
    d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e)
pnpm=$(get https://github.com/pnpm/pnpm/releases/download/v12.29.0/pnpm-win32-x64.zip \
    0b8b9573e705d006127853a4cc4f8214d549e112600ad07d0ac2041e2a197adb)

# Without its sign-in helper (and what only that uses) and document converters: BosBooks is public and uses neither.
unzip -qo "$git" -d tools/windows/git -x '*/git-credential-manager*' '*/libSkiaSharp.dll' '*/libHarfBuzzSharp.dll' \
    '*/av_libglesv2.dll' '*/msalruntime.dll' '*/docx*' '*/blocked-file-util.exe'
# BosBooks runs its update script with bash, and MinGit has Bash only under the name sh.
cp tools/windows/git/usr/bin/sh.exe tools/windows/git/usr/bin/bash.exe
# Only the program and its licence: BosBooks's commands never call npm.
root=$(basename "$node" .zip)
unzip -qoj "$node" "$root/node.exe" "$root/LICENSE" -d tools/windows/node
unzip -qo "$pnpm" -d tools/windows/pnpm
cp windows/run.cmd windows/gitconfig windows/NOTICES.txt tools/windows/
cp LICENSE tools/windows/LICENSE.txt
python3 -I -X utf8 scripts/libraries.py x86_64-pc-windows-msvc > tools/windows/LIBRARIES.txt
