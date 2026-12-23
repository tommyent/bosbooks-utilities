sleep 1 2>/dev/null
cat >&2 <<'EOF'
The update conflicts with your changes in:
cloudflare.config.ts
src/client/app.tsx
EOF
exit 2
