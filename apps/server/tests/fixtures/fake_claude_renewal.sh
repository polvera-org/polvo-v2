#!/bin/sh
# Stands in for the sandbox in which Claude Code renews its sign-in. It gets
# <guest folder>=<host folder>…, then -- and what to run. The file `next` in the data folder says
# what happens; each start is a line in `renewals`. It fails at its end, which must not matter.
for arg in "$@"; do
  case "$arg" in /auth/claude=*) folder="${arg#*=}" ;; esac
done
data="$folder/../.."
echo "$*" >> "$data/renewals"
save() {
  printf '{"claudeAiOauth":{"accessToken":"%s","expiresAt":%s}}' "$1" "$2" > "$folder/new"
  mv "$folder/new" "$folder/.credentials.json"
}
later=$((($(date +%s) + 28800) * 1000))
case "$(cat "$data/next")" in
  renew) sleep 1 && save second-token "$later" ;;
  refuse) save "" 0 ;;
  # Another process holds the lock, and saves the token after this one has ended.
  elsewhere) (sleep 2 && save second-token "$later") > /dev/null 2>&1 & ;;
esac
echo "first-token second-token" >&2
exit 1
