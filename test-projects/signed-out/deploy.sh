sleep 1 2>/dev/null
# Text from cf 1.1.0's source.
cat >&2 <<'EOF'
In a non-interactive environment, it's necessary to set a CLOUDFLARE_API_TOKEN environment variable for cf to work. Please go to https://developers.cloudflare.com/fundamentals/api/get-started/create-token/ for instructions on how to create an api token, and assign its value to CLOUDFLARE_API_TOKEN.
EOF
exit 1
