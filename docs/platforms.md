# Platforms

What types and reads strokes on each platform. The permissions that this takes are in [trouble_shooting.md](trouble_shooting.md#permissions).

## Output

Output works on:

| Platform       | Backend       | Needs                                                                                         |
|----------------|---------------|-----------------------------------------------------------------------------------------------|
| macOS          | Quartz events | [Accessibility permission](trouble_shooting.md#permissions)                                   |
| Windows        | `SendInput`   |                                                                                               |
| Linux, X11     | XTEST         |                                                                                               |
| Linux, Wayland | uinput        | [write access to `/dev/uinput`](trouble_shooting.md#permissions), `keyboard_layout` if not US |

## Machines

Strokes come from all of these machines at once, each with its own chords and [keymap](keys.md):

| Machine      | Device                                                     | Needs                                                                                                                                                                    |
|--------------|------------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `plover-hid` | Plover HID protocol over USB                               | Linux: [access to `/dev/hidraw*`](trouble_shooting.md#permissions)                                                                                                       |
| `gemini-pr`  | Gemini PR protocol over a serial port                      | Linux: [access to the port](trouble_shooting.md#permissions), often by the group `dialout` or `uucp`                                                                     |
| `keyboard`   | The keyboard of the computer, with Plover's default keymap | macOS: [Accessibility permission](trouble_shooting.md#permissions). Linux: [read access to `/dev/input`, write access to `/dev/uinput`](trouble_shooting.md#permissions) |

Every Plover HID device is read, also one plugged in later. The other machines are off until you turn them on in the list of the devices, which the GUI opens from the status in the bar and the TUI with `i`, or with `keyboard` and `serial_ports` in the [configuration](config.md):

- The keyboard of the computer types no letters while it is on.
- Any USB serial port is in the list, as nothing tells whether it is a Gemini PR keyboard before it strokes. Opening the port of another device can restart it, such as an Arduino.

While `keyboard` and output are on, its letters, digits and punctuation are strokes in every application. Keys held with a modifier work as usual, and so do all keys once `Enable steno` is off, with `ctrl+o` in the TUI. The GUI and the TUI remember it for the next run, in `state.toml` in `$XDG_STATE_HOME/qlover`, or else in the state or local data directory of the platform.
