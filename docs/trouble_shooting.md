# Troubleshooting

## Permissions

Qlover detects the permissions that it lacks and tells how to grant them: the GUI over the bottom of its window, the TUI at the top, and `qlover headless` in its log. It checks again every second, so most take effect without a restart. Hiding the advice, with its button or `g` in the TUI, leaves a short notice that brings it back.

| Platform                  | Permission                         | For                | Detected | Granted by                                                    |
|---------------------------|------------------------------------|--------------------|----------|---------------------------------------------------------------|
| macOS                     | Accessibility                      | output, `keyboard` | yes      | [System Settings](#permissions-on-macos), which the GUI opens |
| Windows                   | none                               |                    |          |                                                               |
| Windows                   | same rights as the focused window  | output, `keyboard` | no       | running Qlover as administrator too                           |
| Linux, X11                | none                               | output             |          |                                                               |
| Linux, Wayland or console | write access to `/dev/uinput`      | output             | yes      | udev rule                                                     |
| Linux                     | write access to `/dev/uinput`      | `keyboard`         | yes      | udev rule                                                     |
| Linux                     | read access to `/dev/input/event*` | `keyboard`         | yes      | group `input`, then a new login                               |
| Linux                     | access to `/dev/hidraw*`           | `plover-hid`       | yes      | udev rule for the device                                      |
| Linux                     | access to the serial port          | each serial port   | yes      | the group of the port, then a new login                       |

### Permissions on macOS

macOS lets an application type into others and read the keyboard only with a permission in System Settings → Privacy & Security, whose name depends on the version:

| macOS          | Name                             |
|----------------|----------------------------------|
| 26 and older   | Accessibility                    |
| 27.0 to 27.2   | Device Control and Data Access   |
| 27.3 and newer | System & App Protection Override |

Since macOS 27.3, Qlover does not appear in the list by itself:

1. Click the plus button and choose Qlover.
2. Click Override System Protections. With Choose Apps, Qlover could type only into the applications that you pick, and may not notice that the others are missing.
3. Click OK beside each item, then Allow System & App Protection Override, and enter your password.

What you allowed before the update stays allowed. To undo it, select Qlover and click the minus button. The list named Accessibility is now only for assistive applications, such as screen readers.

On older versions, turn Qlover on in the list, and off to undo it.

The permission belongs to the application that started Qlover. With `cargo run` that is usually the terminal, so another terminal needs it again.

Qlover from Nix may need it again after an update, as macOS cannot tell that the new program is the same application. If it is in the list but Qlover still asks, remove it there with the minus button and add it again.

### Permissions on Linux

Qlover suggests a command, but never runs it. It is a possible solution, not the only one: your distribution may have its own way to grant the access, which is better then. The command uses `sudo` because it changes the system, while Qlover itself needs no root.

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

`uaccess` gives access to the user who is logged in at the computer. Every program of that user can then type through `/dev/uinput`, not only Qlover. To undo it, remove the files and restart:

```sh
sudo rm /etc/udev/rules.d/70-qlover-*.rules
```

The number of the file must be below 73, or udev ignores `uaccess`.

For the keyboards in `/dev/input` and for serial ports, the command adds you to the group that may use them. The group `input` lets every program that you run read your keyboard, so join it only to stroke on the keyboard of the computer. To undo it, run `sudo gpasswd -d "$USER" <group>`, then log out and in again.

### Permissions on NixOS

The command for a udev rule does not work on NixOS, which manages `/etc/udev/rules.d` itself. Add the rules to the configuration of the system instead, with `services.udev.packages`, as `services.udev.extraRules` come too late for `uaccess`.

The strict configuration gives access to one HID device. Copy its rule, with the USB IDs filled in, from the command that Qlover suggests while the device is plugged in, and add a line for each further device:

```nix
{ pkgs, ... }:
{
  services.udev.packages = [
    (pkgs.writeTextDir "lib/udev/rules.d/70-qlover.rules" ''
      KERNEL=="hidraw*", ATTRS{idVendor}=="<vendor>", ATTRS{idProduct}=="<product>", TAG+="uaccess"
    '')
  ];
}
```

The permissive configuration gives access to every HID device, so it needs no IDs. Every program that you run can then also read your other keyboards and talk to devices such as security keys:

```nix
{ pkgs, ... }:
{
  services.udev.packages = [
    (pkgs.writeTextDir "lib/udev/rules.d/70-qlover.rules" ''
      KERNEL=="hidraw*", SUBSYSTEM=="hidraw", TAG+="uaccess"
    '')
  ];
}
```

To type on Wayland or the console, or to stroke on the keyboard of the computer, add the rule for `/dev/uinput` to the same file, and load its driver:

```nix
boot.kernelModules = [ "uinput" ];
```

After `nixos-rebuild switch`, plug the device in again. For a serial port or the keyboards in `/dev/input`, add the group to `users.users.<name>.extraGroups`, then log out and in again.

## macOS does not open Qlover

Qlover is signed, but not by a certificate of Apple, so macOS blocks it the first time if a browser downloaded it. Open it once, then click Open Anyway in System Settings → Privacy & Security, or [install it with `curl`](../README.md#running). Versions that Qlover installs itself open without that, and keep the Accessibility permission.

## Wrong letters, or text left after an undo

Some applications, such as Notepad on Windows 11, lose keys that come too fast, so Qlover waits 20 ms after each key. Have it wait longer, or type faster with a shorter wait, by `Delay after each key (ms)` in the settings or in the configuration file:

```toml
[profiles."my profile"] # or the name of yours
key_delay_ms = 30
```
