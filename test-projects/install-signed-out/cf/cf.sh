#!/usr/bin/env sh
# Stand-in for Cloudflare's cf. It contacts nothing, and notes each call in calls.txt.
echo "cf $*" >> calls.txt
case "$*" in
  "auth login") echo "Device authorization timed out after 5 minutes. Please run \`cf auth login\` again to obtain a new code." >&2; exit 1 ;;
  "workers secrets list") echo "[10007] This Worker does not exist on your account." >&2; exit 1 ;;
  "workers secrets update APP_URL "*) echo "Updated" ;;
  *) echo "stand-in cf: unknown command $*" >&2; exit 64 ;;
esac
