#!/bin/sh
# Stands in for the sandbox of an action: runs the program on the host, in the folder that the
# sandbox would show as /extension. It gets <guest folder>=<host folder>…, then -- and what to run.
for arg in "$@"; do
  case "$arg" in /extension=*) cd "${arg#*=}" || exit 1 ;; esac
done
while [ "$1" != "--" ]; do shift; done
shift
exec "$@"
