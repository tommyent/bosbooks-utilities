#!/bin/sh
# stand-in-github.sh <install-* stand-in> <new folder>: makes a bare repo from the stand-in, to clone
# from instead of GitHub, and prints its path.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
git init -q --bare -b main "$2/freshbos.git"
# Only the stand-in's own files, not what a run left in its folder.
export GIT_DIR="$2/freshbos.git" GIT_WORK_TREE="$here/$1"
cd "$here/$1"
git add .
git -c user.name=stand-in -c user.email=stand-in@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm "Stand-in for BosBooks"
echo "$2/freshbos.git"
