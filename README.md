# qlover

WIP stenography engine in Rust that learns from [Plover](https://github.com/openstenoproject/plover).

## Platforms

qlover runs on macOS, Windows and Linux, with X11 or Wayland. It reads strokes from a Plover HID device, a Gemini PR device or the keyboard of the computer. See [docs/platforms.md](docs/platforms.md) for the permissions that these need.

## Running

```sh
nix run github:toyboot4e/qlover-systems # GUI, with English Stenotype, Lapwing and Pinchord
nix run github:toyboot4e/qlover-systems -- tui # TUI
nix run github:toyboot4e/qlover-systems#qlover-tui # TUI, built without the GUI
nix run github:toyboot4e/qlover # GUI, without systems
```

Local development:

```sh
git clone https://github.com/toyboot4e/qlover-systems ../qlover-systems
cargo run -p qlover-app -- plugin fetch ../qlover-systems # its dictionaries
just run # GUI, with these systems
just run tui
```

In the Nix shell, `cargo` goes through [mbx](https://github.com/jdx/mr-boxington), which shares builds between worktrees. It moves `target` to its cache and links to it, unless `MBX_TARGET_VIEWS=0`.

## Configuration

qlover comes without steno systems. Install [qlover-systems](https://github.com/toyboot4e/qlover-systems), which has English Stenotype, Lapwing and Pinchord, with `qlover`, which needs `git` for it:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-systems
```

The GUI and the TUI change the settings and save them to `config.toml`, where every field is optional. `qlover doctor` checks it. See [docs/config.md](docs/config.md) for where it is, its fields, plugins and dictionaries.

## Usage

`qlover` opens the GUI, or the TUI if built without the GUI. `qlover tui` runs the TUI, and `qlover headless` only prints strokes and messages.

The TUI and the GUI show the last stroke on a steno keyboard, the outlines of your last words, and the strokes made, also as Plover's paper tape. Both can:

- look up the outlines of a text and the text of an outline, and add translations to any enabled dictionary file, starting from the last stroke or word
- find the entries of the dictionaries by the start of their outline or text, change and remove them, and undo that
- enable, add, remove and reorder dictionaries, and save that to the profile
- change the [settings of the profile](docs/config.md#fields) and save them to it; the default dictionaries of a system give way to those of the next one
- switch to another profile, make it the default one, add one with the default settings or as a copy of the profile in use, rename, reorder and remove them
- save the strokes shown to a text file next to the configuration file
- list the Plover HID devices and USB serial ports plugged in, and pick one
- switch to the `config.toml` of another directory and its default profile

The profile, the protocol, the device, the keyboard and the dictionaries are there without opening the settings. In the GUI, the connection at the top opens the list of the devices, and typing the start of a name finds it in any list that drops down. Press `?` in the TUI for its keys. What its screen shows also takes clicks, or `Tab`, the arrow keys and `Enter`; most terminals select text with the mouse while `Shift` or `Option` is held. `Cmd+,`, or `Ctrl+,` outside macOS, opens the settings of the GUI, and `Cmd+W` closes its window on macOS. The GUI adds dictionary files that you open or drop on its window, reorders them as you drag them or press `Alt` and an arrow key on the selected one, puts another one in the place of any with the list at its right, and follows the light or dark appearance of the system unless you pick one in its settings. The lookup, the dictionaries, the strokes and the messages each have a tab, and that of the messages counts the errors that you have not seen.

On macOS and Windows, closing the window of the GUI leaves it running in the menu bar or the system tray, unless [`keep_running`](docs/config.md#fields) is off. The menu of the icon shows the window, disables steno, reconnects the device and quits, and the icon is faint while steno is disabled. With `start_minimized`, the GUI starts with only the icon. Starting the GUI again with the same configuration directory shows the window of the one that runs.

`{PLOVER:lookup}`, `{PLOVER:add_translation}`, `{PLOVER:suggestions}`, `{PLOVER:configure}`, `{PLOVER:focus}`, `{PLOVER:reload_dictionaries}`, `{PLOVER:reload_config}` and `{PLOVER:reconnect_machine}` work as in Plover, but a terminal cannot focus itself.

`qlover send-command lookup` has the running qlover do `{PLOVER:lookup}`, and any other of those commands, as `plover_send_command` does. It finds the qlover that started with the same configuration directory.

`just run-test` runs the GUI with the test configuration and dictionaries in `qlover/testdata`. `just run-as windows` runs it with its window as on Windows, or on `linux` or `macos`: only what qlover draws changes, not the frame of the window, the tray, the dialogs or typing.

Debug builds link the large dependencies of the GUI dynamically, except on Windows, so that rebuilds are faster. `--no-default-features --features gui` links them statically, and `--no-default-features` alone builds qlover without the GUI.

## License

[CC0 1.0](LICENSE). Steno systems have licenses of their own.
