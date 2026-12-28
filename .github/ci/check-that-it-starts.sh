#!/usr/bin/env bash
set -euo pipefail

if [ -z "${INSIDE_A_PRIVATE_SESSION:-}" ]; then
    export INSIDE_A_PRIVATE_SESSION=1
    exec dbus-run-session -- xvfb-run --auto-servernum "$0" "$@"
fi

home=$(mktemp -d)
mkdir -m 700 "$home/runtime"
export HOME=$home XDG_RUNTIME_DIR=$home/runtime GDK_BACKEND=x11 GSK_RENDERER=cairo
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME XDG_STATE_HOME

"$@" > "$home/output" 2>&1 &
program=$!
for _ in $(seq 120); do
    if [[ $(xwininfo -root -tree) == *'"Pigoune"'* ]]; then
        echo "Pigoune opened its window"
        kill "$program"
        exit 0
    fi
    if ! kill -0 "$program" 2> /dev/null; then
        break
    fi
    sleep 0.5
done
echo "Pigoune did not open its window" >&2
cat "$home/output" >&2
exit 1
