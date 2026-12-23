#!/bin/sh
# Stands in for the sandbox that asks Antigravity for its limits. It gets <guest folder>=<host
# folder>…, then -- and what to run. It adds a line to the file "asked" in the login folder, and
# fails with a secret in its last words when that folder has a file named "fail".
for arg in "$@"; do
  case "$arg" in /auth/antigravity=*) login="${arg#*=}" ;; esac
done
case "$*" in *"/opt/polvo/bin/agy usage --json") ;; *) exit 2 ;; esac
echo once >> "$login/asked"
if [ -e "$login/fail" ]; then
  echo "token secret-token is not valid" >&2
  exit 1
fi
sleep 1
cat <<'JSON'
{"num_turns": 0, "conversation_id": "", "command": {"data": {"groups": [
  {"buckets": [
    {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.996, "reset_time": "2099-01-04T09:00:00Z"},
    {"id": "gemini-5h", "window": "5h", "remaining_fraction": 0.985, "reset_time": "2099-01-01T09:00:00Z"}]},
  {"buckets": [{"id": "3p-weekly", "window": "weekly", "remaining_fraction": 1}]}]}}}
JSON
