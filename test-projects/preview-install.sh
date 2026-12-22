#!/bin/sh
# preview-install.sh <install-* stand-in> <app>: opens the app so that Install uses the stand-in and
# not GitHub. Opened any other way, Install makes a real Worker in your Cloudflare account.
set -eu
repo=$("$(dirname "$0")/stand-in-github.sh" "$1" "$(mktemp -d)")
open -n --env FRESHBOS_UPSTREAM_URL="$repo" "$2"
echo "Before pressing Install, check that the window says it downloads from $repo"
