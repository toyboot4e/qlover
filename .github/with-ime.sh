#!/bin/sh
# Runs a command with IBus and Mozc, in an X11 display and a D-Bus session of its own.
set -eu

if [ "${1-}" != --inside ]; then
    exec dbus-run-session -- xvfb-run --auto-servernum --server-args=-noreset "$0" --inside "$@"
fi
shift

export GTK_IM_MODULE=ibus LANG=C.UTF-8 NO_AT_BRIDGE=1
# Without `-noreset`, the server forgets the layout with the last client.
setxkbmap -model jp106 -layout jp
ibus-daemon --daemonize --replace --panel=disable --config=disable
# The daemon starts the engine when it can.
for _ in $(seq 50); do
    ibus engine mozc-jp 2> /dev/null && break
    sleep 0.2
done
[ "$(ibus engine)" = mozc-jp ]
"$@"
