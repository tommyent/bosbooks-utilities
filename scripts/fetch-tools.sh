#!/bin/sh
# Fetches the Git, Node and pnpm that go inside the app into tools/app, and Sparkle into tools/sparkle, each checked
# against the checksum its makers publish. To move to a new version, change its lines here and in NOTICES.txt.
#   Git: github.com/desktop/dugite-native, the relocatable Git inside GitHub Desktop
#   Node: nodejs.org/dist/<version>/SHASUMS256.txt, a version BosBooks's package.json allows
#   pnpm: github.com/pnpm/pnpm, the version in BosBooks's package.json, so it needn't fetch another
#   Sparkle: github.com/sparkle-project/Sparkle, which updates the app, and the tools that sign its updates
set -eu
cd "$(dirname "$0")/.."

get() { # get <url> <sha256>
    file="tools/downloads/$(basename "$1")"
    [ -f "$file" ] || curl -fsSL --retry 2 --remove-on-error -o "$file" "$1"
    echo "$2  $file" | shasum -a 256 -c - >&2
    echo "$file"
}

mkdir -p tools/downloads tools/app/git tools/app/node tools/app/pnpm tools/sparkle
git=$(get https://github.com/desktop/dugite-native/releases/download/v2.56.1-1/dugite-native-v2.56.1-43cd244-macOS-arm64.tar.gz \
    50d3cc0c2370304a137f52083912607b458fd05b2e1fed323379a8d264b5582a)
node=$(get https://nodejs.org/dist/v26.15.1/node-v26.15.1-darwin-arm64.tar.xz \
    6c0bb15defe2f5ce840456c1fbb47a9e53a5783ae6a6da0014b73bb81f0d2d20)
pnpm=$(get https://github.com/pnpm/pnpm/releases/download/v12.29.0/pnpm-darwin-arm64.tar.gz \
    4718bb2908ac21ceab16abc4d9d075d9ef4c4998982e95b334846f9386381a52)
sparkle=$(get https://github.com/sparkle-project/Sparkle/releases/download/2.11.1/Sparkle-2.11.1.tar.xz \
    d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98)

# Without its sign-in helper (a whole .NET) and large-file support: BosBooks is public and uses neither.
tar -xzf "$git" -C tools/app/git --exclude '*.dll' --exclude '*.dylib' --exclude '*.json' \
    --exclude '*/git-lfs' --exclude '*/git-credential-manager*' --exclude '*/createdump' --exclude '*/scalar'
# Only the program and its licence: BosBooks's commands never call npm.
tar -xJf "$node" -C tools/app/node --strip-components 1 '*/bin/node' '*/LICENSE'
tar -xzf "$pnpm" -C tools/app/pnpm
tar -xJf "$sparkle" -C tools/sparkle
cp scripts/run-tool.sh tools/app/run
cp scripts/gitconfig scripts/NOTICES.txt tools/app/
