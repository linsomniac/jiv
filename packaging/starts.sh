#!/bin/sh
# Usage: starts.sh COMMAND...
# Succeeds if the command opens a picture and is still running a few seconds later.
# Catches libraries that are only looked for once a window opens.
picture=$(mktemp -d)/red.ppm
printf 'P3 2 2 255 255 0 0 255 0 0 255 0 0 255 0 0\n' > "$picture"
"$@" "$picture" &
pid=$!
sleep 8
if kill -0 "$pid" 2>/dev/null; then
    kill "$pid"
    echo "started"
else
    wait "$pid"
    echo "exited early with status $?" >&2
    exit 1
fi
