# Platforms and permissions

What types and reads strokes on each platform, and the permissions that this takes.

## Output

Output works on:

| Platform       | Backend       | Needs                                                                         |
|----------------|---------------|-------------------------------------------------------------------------------|
| macOS          | Quartz events | [Accessibility permission](#permissions)                                      |
| Windows        | `SendInput`   |                                                                               |
| Linux, X11     | XTEST         |                                                                               |
| Linux, Wayland | uinput        | [write access to `/dev/uinput`](#permissions), `XKB_DEFAULT_LAYOUT` if not US |

## Machines

Strokes come from one of these machines:

| Machine      | Device                                                     | Needs                                                                                                                              |
|--------------|------------------------------------------------------------|------------------------------------------------------------------------------------------------------------------------------------|
| `plover-hid` | Plover HID protocol over USB                               | Linux: [access to `/dev/hidraw*`](#permissions)                                                                                    |
| `gemini-pr`  | Gemini PR protocol over a serial port                      | Linux: [access to the port](#permissions), often by the group `dialout` or `uucp`                                                  |
| `keyboard`   | The keyboard of the computer, with Plover's default keymap | macOS: [Accessibility permission](#permissions). Linux: [read access to `/dev/input`, write access to `/dev/uinput`](#permissions) |

While `keyboard` is the machine and output is on, its letters, digits and punctuation are strokes in every application. Keys held with a modifier work as usual, and so do all keys once `Enable steno` is off, with `ctrl+o` in the TUI. The GUI and the TUI remember it for the next run, in `state.toml` in `$XDG_STATE_HOME/qlover`, or else in the state or local data directory of the platform.

## Permissions

qlover detects the permissions that it lacks and tells how to grant them: the GUI and the TUI above everything else, `qlover` in its log. It checks again every second, so most take effect without a restart. Hiding the advice, with its button or `g` in the TUI, leaves a short notice that brings it back.

| Platform                  | Permission                         | For                | Detected | Granted by                                                                |
|---------------------------|------------------------------------|--------------------|----------|---------------------------------------------------------------------------|
| macOS                     | Accessibility                      | output, `keyboard` | yes      | System Settings → Privacy & Security → Accessibility, which the GUI opens |
| Windows                   | none                               |                    |          |                                                                           |
| Windows                   | same rights as the focused window  | output, `keyboard` | no       | running qlover as administrator too                                       |
| Linux, X11                | none                               | output             |          |                                                                           |
| Linux, Wayland or console | write access to `/dev/uinput`      | output             | yes      | udev rule                                                                 |
| Linux                     | write access to `/dev/uinput`      | `keyboard`         | yes      | udev rule                                                                 |
| Linux                     | read access to `/dev/input/event*` | `keyboard`         | yes      | group `input`, then a new login                                           |
| Linux                     | access to `/dev/hidraw*`           | `plover-hid`       | yes      | udev rule for the device                                                  |
| Linux                     | access to the serial port          | `gemini-pr`        | yes      | the group of the port, then a new login                                   |

### Permissions on macOS

macOS lets an application type into others and read the keyboard only with the Accessibility permission. To undo it, turn qlover off in System Settings → Privacy & Security → Accessibility.

The permission belongs to the application that started qlover. With `cargo run` that is usually the terminal, so another terminal needs it again.

### Permissions on Linux

qlover suggests a command, but never runs it. It is a possible solution, not the only one: your distribution may have its own way to grant the access, which is better then. The command uses `sudo` because it changes the system, while qlover itself needs no root.

For `/dev/uinput`, through which a program acts as a keyboard, and for a HID device, the command adds a udev rule:

| Part                                                       | What it does                                          |
|------------------------------------------------------------|-------------------------------------------------------|
| `modprobe uinput`                                          | Loads the driver of `/dev/uinput`, only for that file |
| `echo '…' \| sudo tee /etc/udev/rules.d/70-qlover-….rules` | Writes the rule to a file of its own                  |
| `udevadm control --reload`                                 | Has udev read the rules again                         |
| `udevadm trigger --subsystem-match=…`                      | Applies them to the devices there, without a restart  |

The rules are:

```udev
# /etc/udev/rules.d/70-qlover-uinput.rules
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
# /etc/udev/rules.d/70-qlover-<vendor>-<product>.rules, with the USB IDs of the device
KERNEL=="hidraw*", ATTRS{idVendor}=="<vendor>", ATTRS{idProduct}=="<product>", TAG+="uaccess"
```

`uaccess` gives access to the user who is logged in at the computer. Every program of that user can then type through `/dev/uinput`, not only qlover. To undo it, remove the files and restart:

```sh
sudo rm /etc/udev/rules.d/70-qlover-*.rules
```

The number of the file must be below 73, or udev ignores `uaccess`. On NixOS, add the rules with `services.udev.packages`, as `services.udev.extraRules` come too late.

For the keyboards in `/dev/input` and for serial ports, the command adds you to the group that may use them. The group `input` lets every program that you run read your keyboard, so join it only for the machine `keyboard`. To undo it, run `sudo gpasswd -d "$USER" <group>`, then log out and in again.
