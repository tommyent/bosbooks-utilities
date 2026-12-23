sleep 1 2>/dev/null
echo "Fetching"
cat >&2 <<'EOF'
fatal: something nobody has seen before
EOF
exit 7
