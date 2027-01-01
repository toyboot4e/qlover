#!/bin/sh
# Runs a command in a headless Sway with a German layout that reads the keyboards of the system, as root.
set -eu

XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR LIBSEAT_BACKEND=builtin WLR_BACKENDS=headless,libinput WLR_RENDERER=pixman
export WLR_LIBINPUT_NO_DEVICES=1
config=$XDG_RUNTIME_DIR/config
echo 'input * xkb_layout de' > "$config"
sway --unsupported-gpu --config "$config" > "$XDG_RUNTIME_DIR/log" 2>&1 &
sway=$!
trap 'kill "$sway"; wait "$sway" || true; rm -r "$XDG_RUNTIME_DIR"' EXIT
for _ in $(seq 50); do
    socket=$(find "$XDG_RUNTIME_DIR" -name 'wayland-?' -type s)
    [ -n "$socket" ] && break
    sleep 0.1
done
if [ -z "$socket" ]; then
    cat "$XDG_RUNTIME_DIR/log" >&2
    exit 1
fi
WAYLAND_DISPLAY=$(basename "$socket") "$@"
