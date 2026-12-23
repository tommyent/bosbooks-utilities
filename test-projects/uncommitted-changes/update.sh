sleep 1 2>/dev/null
cat >&2 <<'EOF'
Commit or stash your changes first.
EOF
exit 1
