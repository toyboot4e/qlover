#!/usr/bin/env bash
# Runs the end-to-end tests with the programs of `default.nix`, which are needed beside it.
set -eu

run() {
    "$QLOVER_TESTS" --ignored --test-threads=1 "$@"
}

# A container has neither the devices made after its start nor a service that tells of them.
if [ ! -e /run/udev/control ]; then
    devices=$(mktemp -d)
    mount -t devtmpfs devices "$devices"
    mkdir -p /dev/input /run/udev
    mount --bind "$devices/input" /dev/input
    "$UDEVD" --daemon
    udevadm trigger --subsystem-match=input
    udevadm settle
fi

run output::uinput::e2e --skip a_wayland_
sh "$WITH_WAYLAND" "$QLOVER_TESTS" --ignored output::uinput::e2e::a_wayland_
xvfb-run --auto-servernum --server-args=-noreset \
    "$QLOVER_TESTS" --ignored --test-threads=1 output::x11::e2e

# IBus takes no connections of root.
home=$(mktemp -d)
chown nobody "$home"
cd "$home" || exit
HOME=$home setpriv --reuid=nobody --clear-groups \
    bash "$WITH_IME" "$QLOVER_TESTS" --ignored --test-threads=1 output::x11::ime
