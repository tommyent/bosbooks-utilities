#!/usr/bin/env sh
# Stand-in for Cloudflare's cf. It contacts nothing, keeps the Worker's backup code in secret.json,
# and notes each call in calls.txt. A file named "keep" makes removing the code fail.
echo "cf $*" >> calls.txt
if [ -e offline ] && [ -e secret.json ]; then echo "connection lost" >&2; exit 1; fi
case "$*" in
  "workers secrets list") echo SETTINGS_ENCRYPTION_KEY; [ ! -e secret.json ] || echo BACKUP_TOKEN ;;
  "workers secrets bulk-edit --file "*)
    [ "$OS" = Windows_NT ] || [ "$(stat -f %Lp "$5")" = 600 ] || { echo "others can read the code" >&2; exit 1; }
    cp "$5" secret.json ;;
  "workers secrets delete BACKUP_TOKEN --force")
    [ ! -e keep ] || { echo "connection reset by the server" >&2; exit 1; }
    rm secret.json ;;
  *) echo "stand-in cf: unknown command $*" >&2; exit 64 ;;
esac
