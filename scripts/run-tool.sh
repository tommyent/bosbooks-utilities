#!/bin/sh
# run <command>: runs it with the app's own Git, Node and pnpm. The app uses this, and so do the
# commands it gives people to paste into Terminal.
here=$(cd "$(dirname "$0")" && pwd)
export PATH="$here/pnpm:$here/node/bin:$here/git/bin:$PATH"
export GIT_EXEC_PATH="$here/git/libexec/git-core"
export GIT_TEMPLATE_DIR="$here/git/share/git-core/templates"
export GIT_CONFIG_SYSTEM="$here/gitconfig"
exec "$@"
