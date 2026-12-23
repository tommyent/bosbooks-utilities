sleep 1 2>/dev/null
# Made-up wording: any deploy failure the app doesn't know.
echo 'Uploading 42 of 97 assets'
cat >&2 <<'EOF'
ERROR  The upload stopped: connection reset by the server.
EOF
exit 1
