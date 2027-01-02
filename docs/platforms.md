# Platforms

What types and reads strokes on each platform. The permissions that this takes are in [trouble_shooting.md](trouble_shooting.md#permissions).

## Output

Output works on:

| Platform       | Backend       | Needs                                                                                         |
|----------------|---------------|-----------------------------------------------------------------------------------------------|
| macOS          | Quartz events | [Accessibility permission](trouble_shooting.md#permissions)                                   |
| Windows        | `SendInput`   |                                                                                               |
| Linux, X11     | XTEST         |                                                                                               |
| Linux, Wayland | uinput        | [write access to `/dev/uinput`](trouble_shooting.md#permissions)                              |

### Keyboard layouts

Strokes do not depend on the keyboard layout of the computer, but output does wherever it is sent as key presses: a press names a key, and the system turns it into a character by its layout. Shortcuts and input methods need key presses on every platform, and on Linux all text is sent so.

| Platform       | Plain text          | Shortcuts, and text for an input method | Layout used for key presses                                                  |
|----------------|---------------------|-----------------------------------------|------------------------------------------------------------------------------|
| macOS          | Unicode, any layout | key presses                             | the current one, or else US                                                  |
| Windows        | Unicode, any layout | key presses                             | that of the focused window                                                   |
| Linux, X11     | key presses         | key presses                             | that of the X server                                                         |
| Linux, Wayland | key presses         | key presses                             | `keyboard_layout`, else that of the compositor, else of `XKB_DEFAULT_LAYOUT` |

What happens to a character that the layout has no key for depends on the platform:

- On X11, Qlover gives it to a key that the keyboard does not have, and takes it back at the end.
- On Wayland, it is dropped. On US, these are `é`, `—`, emoji, kana and kanji among others. The Messages tab, or the log without a window, tells each one once, and the row of a dictionary counts the entries that write any.
- With `unicode_input`, Wayland types it as `Ctrl+Shift+U` and its code point instead. That needs IBus or Fcitx, and an application that does not use `Ctrl+Shift+U` itself. Qlover cannot tell whether it worked, so it is off at first.

Known problems:

- On Linux, Qlover reads the first layout of a session that has several. Wayland tells only windows in focus which one is active.
- On macOS, text for an input method that is not in the layout, or needs Option, is typed as it is.

### Keys without characters

Key combinations `{#…}` name these keys by their X11 keysyms, in any case, on every platform. A key that a platform lacks is skipped and told as a character without a key is.

| Keys                                                                                                                       | Linux | Windows                                    | macOS                                   |
|----------------------------------------------------------------------------------------------------------------------------|-------|--------------------------------------------|-----------------------------------------|
| `BackSpace` `Return` `Tab` `Escape` `Delete` `Insert` `Home` `End` `Prior` `Next` `Left` `Right` `Up` `Down`               | yes   | yes                                        | yes, `Insert` as Help                   |
| `F1` to `F24`                                                                                                              | yes   | yes                                        | to `F20`                                |
| `KP_0` to `KP_9`, `KP_Add` `KP_Subtract` `KP_Multiply` `KP_Divide` `KP_Decimal` `KP_Separator` `KP_Equal` `KP_Enter`       | yes   | but `KP_Equal`, and `KP_Enter` as `Return` | yes, `KP_Separator` as the comma of JIS |
| `Menu` `Print` `Pause` `Scroll_Lock` `Num_Lock` `Caps_Lock`                                                                | yes   | yes                                        | no                                      |
| `AudioMute` `AudioLowerVolume` `AudioRaiseVolume` `AudioPlay` `AudioStop` `AudioPrev` `AudioNext`, also as `XF86AudioMute` | yes   | yes                                        | no                                      |
| `Henkan_Mode` (`Henkan`) `Muhenkan` `Kanji` `Hangul` `Hangul_Hanja`                                                        | yes   | yes                                        | no                                      |
| `Hiragana` `Eisu_toggle`                                                                                                   | yes   | no                                         | yes, as `かな` and `英数`               |
| `Katakana` `Hiragana_Katakana` `Zenkaku_Hankaku`                                                                           | yes   | no                                         | no                                      |

On Linux a key is found by its keysym in the keyboard layout, and X11 gives one that the layout lacks to a key that the keyboard does not have, as it does characters. Wayland skips it, as it does `F13` to `F24` of most layouts, which give those keys to launchers. The digits and the decimal point of the keypad type what Num Lock makes them type, as the keys themselves do. Windows has the Japanese keys that switch the input method as virtual keys of each keyboard maker, which input methods read as they like, so only `Kanji` is among them.

## Machines

Strokes come from `plover-hid`, `keyboard` and one of the others, which are at serial ports, all at once. Each machine has its own chords and [keymap](keys.md):

| Machine      | Device                                                     | Needs                                                                                                                                                                    |
|--------------|------------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `plover-hid` | Plover HID protocol over USB                               | Linux: [access to `/dev/hidraw*`](trouble_shooting.md#permissions)                                                                                                       |
| `gemini-pr`  | Gemini PR protocol over a serial port                      | Linux: [access to the port](trouble_shooting.md#permissions), often by the group `dialout` or `uucp`                                                                     |
| `tx-bolt`    | TX Bolt protocol over a serial port                        | The same as `gemini-pr`                                                                                                                                                  |
| `passport`   | Passport protocol over a serial port                       | The same as `gemini-pr`                                                                                                                                                  |
| `procat`     | ProCAT writer at a serial port                             | The same as `gemini-pr`                                                                                                                                                  |
| `stentura`   | Stentura writer at a serial port                           | The same as `gemini-pr`                                                                                                                                                  |
| `keyboard`   | Every ordinary keyboard, with Plover's default keymap      | macOS: [Accessibility permission](trouble_shooting.md#permissions). Linux: [read access to `/dev/input`, write access to `/dev/uinput`](trouble_shooting.md#permissions) |

The bar shows which machines are on. The list of the devices turns each on and off, and shows its devices with whether they are connected. The GUI opens it from the bar and has it in the settings, and the TUI opens it with `i`. The [configuration](config.md) has the same as `plover_hid`, `gemini_pr`, `tx_bolt`, `passport`, `procat`, `stentura` and `keyboard`:

- Every Plover HID device is read, also one plugged in later.
- Ordinary keyboards, built in or not, are read together. They are off at first, as they type no letters while they are on. On Linux, one plugged in later is read once you turn them off and on.
- The protocols of serial ports are off at first. Each opens every USB serial port, as nothing tells whether one is a steno keyboard before it strokes. Opening a port can restart another device, such as an Arduino, and Stentura also writes to the ports, as its writers only answer requests.
- A serial port is read as one protocol, so turning one on turns off the others. `serial_ports` in the configuration adds ports that are not USB. Each protocol has a speed, which only matters to writers on a real serial port or an adapter. If yours has another one, pick it by `Serial port speed (baud)` in the settings of the GUI and the TUI, or by `baud_rate` in the configuration.

While `keyboard` and output are on, its letters, digits and punctuation are strokes in every application. Keys held with a modifier work as usual, and so do all keys once `Steno` in the window or `Enable steno` in the tray menu is off, with `Ctrl+E` in the window, or `⌘E` on macOS, and `ctrl+o` in the TUI. The GUI and the TUI remember it for the next run, in `state.toml` in `$XDG_STATE_HOME/qlover`, or else in the state or local data directory of the platform.
