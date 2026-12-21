#!/bin/sh
# Stands in for docker in the sign-in tests: a slow install, then a login (Claude Code or
# Antigravity) that prints its page.
# The install fails when the data folder has a file named fail-install, and takes an hour when
# it has one named slow-install.
#
# A named container runs as a background job, so like a real one it outlives a killed
# `docker run`. While it runs, <data folder>/running/<name> holds its pid, until it ends or
# `docker rm -f <name>` stops it. containers/<name>, next to this link, points `rm` at that file.
#
# `auth status` says signed in when the data folder has a file named signed-in.
index_dir="$(dirname "$0")/containers"
if [ "$1" = rm ]; then
  index="$index_dir/$3"
  [ -f "$index" ] || exit 1
  running=$(cat "$index")
  pid=$(cat "$running")
  pkill -P "$pid"
  kill "$pid"
  rm -f "$running" "$index"
  exit 0
fi

root=$(printf '%s\n' "$@" | sed -n 's|:/opt/polvo\(:ro\)\{0,1\}$||p' | head -n 1)
name=$(printf '%s\n' "$@" | sed -n '/^--name$/{n;p;}' | head -n 1)

container() {
  case "$*" in
    *"bash -lc"*)
      if [ -e "$root/../../slow-install" ]; then
        sleep 3600
      fi
      sleep 3
      if [ -e "$root/../../fail-install" ]; then
        echo "curl: could not resolve host" >&2
        exit 1
      fi
      dist="$root/claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist"
      mkdir -p "$root/bin" "$dist"
      touch "$root/READY" "$root/bin/claude" "$root/bin/agy" "$dist/index.js"
      ;;
    *"auth login"* | *"acp --login"*)
      sleep 1
      echo "Visit https://claude.example/login to sign in"
      sleep 20
      ;;
    *"auth status"*)
      if [ -e "$root/../../signed-in" ]; then
        echo '{"loggedIn":true}'
      else
        echo '{"loggedIn":false}'
      fi
      ;;
  esac
}

if [ -z "$name" ]; then
  container "$@"
  exit
fi
running="$root/../../running/$name"
mkdir -p "$index_dir" "$root/../../running"
container "$@" &
pid=$!
echo "$pid" >"$running"
echo "$running" >"$index_dir/$name"
wait "$pid"
code=$?
rm -f "$running" "$index_dir/$name"
exit "$code"
