# qlover-firmware

The steno engine of Qlover for the firmware of keyboards. [docs/firmware.md](../docs/firmware.md) tells how to set it up.

| Path                                   | Content                                                                                                    |
|----------------------------------------|------------------------------------------------------------------------------------------------------------|
| [`src`](src)                           | The engine as a C library, over [`qlover-core`](../qlover-core)                                            |
| [`include/qlover.h`](include/qlover.h) | The header of the library                                                                                  |
| [`qmk/qlover`](qmk/qlover)             | Module for QMK                                                                                             |
| [`zmk`](zmk)                           | Module for ZMK, which finds it by [`zephyr/module.yml`](../zephyr)                                         |
| [`rmk`](rmk)                           | Crate for RMK, which uses `qlover-core` directly, in its own workspace ([status](../docs/firmware.md#rmk)) |
| [`emulator`](emulator)                 | Test that compares the engine in QEMU with the desktop (`just emulate`)                                    |
| [`uni-v4-test`](uni-v4-test)           | Test on a real Uni v4, through QMK (`just test-uni-v4-qmk`)                                                |

Pins, key matrices and flash chips are up to the firmware of each keyboard.
