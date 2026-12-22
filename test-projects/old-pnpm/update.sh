sleep 1
# The text of wesbos/freshbos#148. The real one comes from pnpm itself, before any script runs.
cat >&2 <<'EOF'
 ERROR  Failed to switch pnpm to v12.29.0. Looks like pnpm CLI is missing at "~/Library/pnpm/.tools/pnpm/12.29.0/bin" or is incorrect
spawnSync ~/Library/pnpm/.tools/pnpm/12.29.0/bin/pnpm ENOEXEC
EOF
exit 1
