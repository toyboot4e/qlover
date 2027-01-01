# Keyboards

Qlover can translate on the keyboard itself, so that it types on any computer without software there. The firmware takes the same engine as the desktop, and the dictionaries of a profile in one file. With QMK, it is tested on a real Uni v4 by `just test-uni-v4-qmk`. ZMK and RMK have not run on a real keyboard yet: the engine is tested in an emulator, and their adapters only build.

## The table

`qlover export` writes the system, dictionaries, orthography and output settings of a profile as a table:

```sh
qlover --profile main export qlover.bin
```

| Default dictionaries of | Table  |
|-------------------------|--------|
| Pinchord                | 0.5 MB |
| English Stenotype       | 2.7 MB |
| Lapwing                 | 7.6 MB |

- `american_english_words.txt` adds 1.4 MB if it is there, and `--no-word-list` leaves it out. The table finds a word by a hash, so it takes another word for a listed one in about one of a million cases.
- `undo_levels` of the profile decides how much memory the engine takes: about 20 KB with 10 levels, 31 KB with 30 and 100 KB with 100. The engine also needs 3.5 KB of stack, and 170 KB of flash.
- Export again after changing the dictionaries, and update the firmware with Qlover: a table of another version does not load.

## Differences from the desktop

- Keyboards type by the keys of the US layout, so the computer has to use that. The adapters pass other characters to a function that a firmware can define.
- Of the commands in `{PLOVER:…}`, only `suspend`, `resume` and `toggle` work. The others go to a function too.
- Systems with a program, such as Mejiro, do not export. Their WebAssembly modules need over 1 MB of memory. A firmware in Rust can set `Table::program` to a program of its own.
- There is no double-tap repeat and no arpeggiate mode.
- Undo stops at text that other keys typed.

## QMK

The module needs an ARM processor, such as the RP2040, [Rust](https://rustup.rs), and QMK of 2025 or later. Add this repository to the modules of QMK or your userspace:

```sh
git submodule add https://github.com/toyboot4e/qlover modules/toyboot4e/qlover
```

Name it in `keymap.json` of the keymap, and put `qlover.bin` in the same folder:

```json
{ "modules": ["toyboot4e/qlover/qlover-firmware/qmk/qlover"] }
```

The keymap uses the steno keys of QMK, `STN_S1` and so on, which work without `STENO_ENABLE`. `QV_TOGG`, `QV_ON` and `QV_OFF` turn the engine on and off. While it is off, the keys go to QMK, which sends them to the computer with `STENO_ENABLE`.

- In `rules.mk`, `QLOVER_TABLE` names another file, and `QLOVER_FLASH_SIZE = 16777216` tells that an RP2040 board has 16 MB of flash. QMK assumes 2 MB.
- In `config.h`, `QLOVER_HEAP_SIZE` is the memory of the engine, 128 KB by default.
- `qlover.h` declares the functions to define for other characters and for commands.

QMK is under the GPL, and so is a firmware built from it, but not Qlover.

## ZMK

The module needs [Rust](https://rustup.rs). Add this repository to `config/west.yml`:

```yaml
manifest:
  remotes:
    - name: toyboot4e
      url-base: https://github.com/toyboot4e
  projects:
    - name: qlover
      remote: toyboot4e
      revision: main
```

Put `qlover.bin` in `config`, and use `&stn` in the keymap:

```dts
#include <behaviors/qlover.dtsi>

// Two keys on one: &stn STN_BOTH(STN_TL, STN_KL)
bindings = <&stn STN_S1 &stn STN_TL &stn STN_PL>;
```

- Use another layer to type without steno. ZMK does not send strokes to the computer.

- `CONFIG_QLOVER_HEAP_SIZE` is 48 KB by default, for up to about 40 undo levels.

- The nRF52840 has 1 MB of flash, which is too small for a table next to ZMK. Flash the table to external flash, and set `CONFIG_QLOVER_TABLE_ADDRESS` to its address. The board has to map that flash as memory, which the module does not do.

- ZMK assumes that an RP2040 board has 2 MB of flash. For 16 MB, add this to the end of the keymap:

  ```dts
  &flash0 { reg = <0x10000000 DT_SIZE_M(16)>; };
  &code_partition { reg = <0x100 (DT_SIZE_M(15) - 0x100)>; };
  &storage_partition { reg = <DT_SIZE_M(15) DT_SIZE_M(1)>; };
  ```

- `CONFIG_QLOVER_KEY_INTERVAL_MS` slows the keys down if Bluetooth drops some.

## RMK

`qlover-firmware/rmk` is a crate with a processor for RMK 0.9, which reads the `steno!` keys of the keymap. It does not build with RMK 0.9.0 at the moment, as it uses a function that is private there.

The engine needs an allocator:

```rust
#[global_allocator]
static HEAP: embedded_alloc::LlffHeap = embedded_alloc::LlffHeap::empty();

// In `main`:
unsafe {
    embedded_alloc::init!(HEAP, 128 * 1024);
}
let table = Table::new(include_bytes!("../qlover.bin")).unwrap();
let mut steno = Steno::new(table);
steno.toggle = Some(31); // `user!(31)`

run_all!(matrix, storage, usb_transport, steno, keyboard).await;
```

Set the size of the flash in `memory.x`, and turn on the feature `ble` for Bluetooth. RMK also sends the steno keys to the computer, so turn the processor off by the toggle key while Qlover or Plover reads the keyboard there.

## Other firmware

`qlover-firmware` is a C library with the header [`qlover.h`](../qlover-firmware/include/qlover.h). It allocates only from memory that the firmware gives it.

```sh
just firmware thumbv6m-none-eabi # target/thumbv6m-none-eabi/firmware/libqlover_firmware.a
just emulate qlover.bin          # types random strokes in QEMU and compares them with the desktop
```

`just emulate` needs `arm-none-eabi-gcc` and `qemu-system-arm`.
