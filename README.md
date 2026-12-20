# qlover

WIP stenography engine in Rust, ported from [Plover](https://github.com/openstenoproject/plover).

## Running

Assumes Plover HID protocol. Output is X11/Linux only.

```sh
nix run github:toyboot4e/qlover#qlover-tui
nix run github:toyboot4e/qlover#qlover-gui
```

Local development:

```sh
just run qlover-tui
just run qlover-gui
```

Reading `/dev/hidraw*` may need a udev rule granting your user access to the device.
