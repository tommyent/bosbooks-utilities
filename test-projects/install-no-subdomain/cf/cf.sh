#!/usr/bin/env sh
# Stand-in for Cloudflare's cf. It contacts nothing, and notes each call in calls.txt.
echo "cf $*" >> calls.txt
case "$*" in
  "auth login") sleep 1 2>/dev/null; echo "Successfully logged in." ;;
  "workers secrets list") echo "[10007] This Worker does not exist on your account." >&2; exit 1 ;;
  "workers secrets update APP_URL "*) echo "Updated" ;;
  *) echo "stand-in cf: unknown command $*" >&2; exit 64 ;;
esac
