sleep 1
echo "Fetching"
cat >&2 <<'EOF'
fatal: something nobody has seen before
EOF
exit 7
