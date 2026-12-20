# qlover

WIP stenography engine in Rust, ported from [Plover](https://github.com/openstenoproject/plover).

## Running

Assumes Plover HID protocol.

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

## Platforms

Output works on:

| Platform | Backend | Needs |
|----------|---------|-------|
| macOS | Quartz events | Accessibility permission |
| Windows | `SendInput` | |
| Linux, X11 | XTEST | |
| Linux, Wayland | uinput | write access to `/dev/uinput`, `XKB_DEFAULT_LAYOUT` if not US |
