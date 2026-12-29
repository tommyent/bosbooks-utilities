# Puts a new version online: one line in versions.txt, newest first, with why it was made and what it runs.
echo "deploy plugins=${BOSBOOKS_PLUGINS-}" >> calls.txt
[ ! -e fail ] || { echo "connection reset by the server"; exit 1; }
id="id-$(($(wc -l < versions.txt) + 1))"
version=$(sed -n 's/.*"version": "\([0-9.]*\)".*/\1/p' package.json)
{ echo "$id upload $version ${BOSBOOKS_PLUGINS-}"; cat versions.txt; } > versions.new && mv versions.new versions.txt
echo "│  Deployed freshbos triggers (0.59 sec)"
echo "│    $(cat site)"
echo "│  Current Version ID: $id"
