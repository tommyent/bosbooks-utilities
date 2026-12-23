sleep 1 2>/dev/null
# Text from cf 1.1.0's source.
cat >&2 <<'EOF'
Not logged in. Your auth token has expired and could not be refreshed, and the environment is non-interactive. Run `cf auth login` in an interactive terminal or set a CLOUDFLARE_API_TOKEN.
EOF
exit 1
