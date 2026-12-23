# Stand-in projects

Each folder looks like Freshbos to the app and holds stub scripts that print and exit as the named failure does. Nothing here contacts Cloudflare.

The app only accepts a folder with its own Git history. To choose one of these in the app, copy it out of this repo and run `git init` in the copy.

For the `missing-*` folders, open the app from Terminal with that folder's fake login shell:

    open --env SHELL="$PWD/test-projects/missing-node/shell" "dist/Freshbos Updater.app"

The `install-*` folders are for Install. They bring their own stub `cf`, so the real one is never run. Quit the app, then open it with:

    test-projects/preview-install.sh install-works "dist/Freshbos Updater.app"
