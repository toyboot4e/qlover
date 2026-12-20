---

title: Getting started
description: Connect a steno machine and write with qlover.
order: 1
---

qlover is a work in progress. It reads strokes from a steno machine, translates them with Plover
dictionaries and types the result into the focused window.

## What you need

- A steno machine that speaks the Plover HID protocol.
- One of the platforms below, with what its output backend needs.

| Platform       | Backend       | Needs                                                         |
| -------------- | ------------- | ------------------------------------------------------------- |
| macOS          | Quartz events | Accessibility permission                                      |
| Windows        | `SendInput`   |                                                               |
| Linux, X11     | XTEST         |                                                               |
| Linux, Wayland | uinput        | Write access to `/dev/uinput`, `XKB_DEFAULT_LAYOUT` if not US |

On Linux, reading `/dev/hidraw*` may need a udev rule granting your user access to the device.

## Run qlover

qlover comes with a terminal frontend and a GUI. See [Download](/download/) for ways to install
them, or run them straight from the repository with Nix:

```sh
nix run github:toyboot4e/qlover#qlover-tui
nix run github:toyboot4e/qlover#qlover-gui
```

In the terminal frontend, `m` switches the chord mode and `q` quits.

## Next

Without a configuration file, qlover uses only its builtin dictionaries. Read
[Configuration](/docs/configuration/) to add your own.
