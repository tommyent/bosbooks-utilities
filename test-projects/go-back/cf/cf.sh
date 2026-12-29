#!/usr/bin/env sh
# Stand-in for Cloudflare's cf. It contacts nothing: versions.txt holds the versions, newest first, and
# "live" the one that was put back. Each call is noted in calls.txt.
echo "cf $*" >> calls.txt
[ ! -e signed-out ] || { echo "No authentication token found." >&2; exit 1; }
live=$(cat live 2>/dev/null || sed -n '1s/ .*//p' versions.txt)
case "$*" in
  "workers deployments list")
    [ -s versions.txt ] || { echo "This Worker does not exist on your account. [code: 10007]" >&2; exit 1; }
    echo '{"deployments":[{"versions":[{"version_id":"'"$live"'","percentage":100}]},{"versions":[{"version_id":"older","percentage":100}]}]}' ;;
  "workers versions get "*)
    case "$(grep "^$4 " versions.txt)" in *" 1") type=worker_loader ;; *) type=ai ;; esac
    echo '{"id":"'"$4"'","bindings":[{"name":"X","type":"'"$type"'"}]}' ;;
  "workers versions list"*)
    # Cloudflare gives 10 at a time unless asked for more.
    head -n "${5:-10}" versions.txt | awk 'BEGIN { printf "[" } { printf "%s{\"id\":\"%s\",\"annotations\":{\"workers/triggered_by\":\"%s\"}}", (NR > 1 ? "," : ""), $1, $2 } END { print "]" }' ;;
  "workers deployments create --strategy percentage --versions "*" --durable-objects-code-update-mode immediate")
    echo "$7" | sed 's/.*"version_id":"\([^"]*\)".*/\1/' > live
    echo "{}" ;;
  *) echo "stand-in cf: unknown command $*" >&2; exit 64 ;;
esac
