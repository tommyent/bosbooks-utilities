# Checks the secrets file the way the app must hand it over, then prints what cf 1.1.0 prints.
echo "deploy $1" >> calls.txt
sleep 1 2>/dev/null
[ "$1" = --secrets-file ] || { echo "no --secrets-file" >&2; exit 1; }
[ "$OS" = Windows_NT ] || [ "$(stat -f %Lp "$2")" = 600 ] || { echo "others can read the secrets file" >&2; exit 1; }
node -e 'const s = JSON.parse(require("fs").readFileSync(process.argv[1])); if (!s.SETTINGS_ENCRYPTION_KEY || !s.SETUP_TOKEN) process.exit(1)' "$2" || { echo "a secret is missing" >&2; exit 1; }
# The text in BosBooks's docs/deploy-cloudflare.md.
cat >&2 <<'EOF'
R2 bucket 'freshbos-receipts' not found (code 10085)
EOF
exit 1
