---

title: Getting started
description: Connect a steno machine and write with qlover.
order: 1
---

qlover is a work in progress. It reads strokes from a steno machine, translates them with Plover
dictionaries and types the result into the focused window.

## What you need

- A steno machine that speaks the Plover HID or the Gemini PR protocol, or a keyboard that takes many
  keys at once.
- One of the platforms below, with what its output backend needs.

| Platform       | Backend       | Needs                                                         |
|----------------|---------------|---------------------------------------------------------------|
| macOS          | Quartz events | Accessibility permission                                      |
| Windows        | `SendInput`   |                                                               |
| Linux, X11     | XTEST         |                                                               |
| Linux, Wayland | uinput        | Write access to `/dev/uinput`, `keyboard_layout` if not US    |

On Linux, reading `/dev/hidraw*` may need a udev rule granting your user access to the device.

qlover detects the permissions that it lacks and tells how to grant them.

## Run qlover

qlover comes with a terminal frontend and a GUI. See [Download](/download/) for ways to install
them, or run them with Nix, with the systems of
[qlover-defaults](https://github.com/toyboot4e/qlover-defaults):

```sh
nix run github:toyboot4e/qlover#with-defaults # GUI
nix run github:toyboot4e/qlover#tui-with-defaults # TUI only
```

Plover HID keyboards work once they are plugged in. To stroke on the keyboard of your computer or on a Gemini PR
keyboard, turn it on in the list of the devices: click the status in the bar of the GUI, or press `i` in the terminal
frontend. There, `e` opens the settings, `m` switches the chord mode and `q` quits.

## Next

Without a configuration file, qlover uses the system `english` with the dictionaries of Plover. Read
[Configuration](/docs/configuration/) to add your own.
