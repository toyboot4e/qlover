# Links the engine and the dictionaries. The keymap sets these in its `rules.mk`:
#
# - `QLOVER_TABLE`: file of `qlover export`, from the folder of the keymap. `qlover.bin` by default.
# - `QLOVER_FLASH_SIZE`: bytes of the flash of an RP2040 board, if it has more than 2 MB.

QLOVER_ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST)))/../../..)

QLOVER_TABLE ?= qlover.bin
QLOVER_TABLE_PATH := $(abspath $(if $(filter /%,$(QLOVER_TABLE)),$(QLOVER_TABLE),$(KEYMAP_PATH)/$(QLOVER_TABLE)))
ifeq ($(wildcard $(QLOVER_TABLE_PATH)),)
    $(error $(QLOVER_TABLE_PATH) does not exist: write it with `qlover export`)
endif

ifeq ($(MCU),cortex-m0plus)
    QLOVER_TARGET := thumbv6m-none-eabi
else ifeq ($(MCU),cortex-m3)
    QLOVER_TARGET := thumbv7m-none-eabi
else ifeq ($(MCU),cortex-m4)
    QLOVER_TARGET := thumbv7em-none-eabi$(if $(filter yes,$(USE_FPU)),hf)
else
    $(error qlover does not run on $(MCU))
endif

QLOVER_LIBRARY := $(QLOVER_ROOT)/target/$(QLOVER_TARGET)/firmware/libqlover_firmware.a

OPT_DEFS += -DQLOVER_TABLE_PATH=\"$(QLOVER_TABLE_PATH)\"
EXTRALDFLAGS += $(QLOVER_LIBRARY)

# `qlover.c` waits for the thread of the engine with `chThdWait`, which ChibiOS has only with this.
OPT_DEFS += -DCH_CFG_USE_WAITEXIT=TRUE

ifneq ($(QLOVER_FLASH_SIZE),)
    # The settings that QMK keeps are at the end of the flash.
    EXTRALDFLAGS += -Wl,--defsym=FLASH_LEN=$(QLOVER_FLASH_SIZE)-65536
    OPT_DEFS += -DWEAR_LEVELING_RP2040_FLASH_SIZE=$(QLOVER_FLASH_SIZE)
endif

# Cargo knows whether the library is up to date.
$(QLOVER_LIBRARY): qlover-library
	@:
.PHONY: qlover-library
qlover-library:
	cd $(QLOVER_ROOT) && cargo build --quiet -p qlover-firmware --profile firmware --target $(QLOVER_TARGET)

$(BUILD_DIR)/$(TARGET).elf: $(QLOVER_LIBRARY)
