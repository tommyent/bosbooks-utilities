# Stand-in projects

Each folder looks like Freshbos to the app and holds stub scripts that print and exit as the named failure does. Nothing here contacts Cloudflare.

For the `missing-*` folders, open the app from Terminal with that folder's fake login shell:

    open --env SHELL="$PWD/test-projects/missing-node/shell" "dist/Freshbos Updater.app"
