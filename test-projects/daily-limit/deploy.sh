sleep 1 2>/dev/null
# The text people report for the running site (wesbos/freshbos#1178); not seen from a deploy.
cat >&2 <<'EOF'
Error: Exceeded allowed rows written in Durable Objects free tier.
EOF
exit 1
