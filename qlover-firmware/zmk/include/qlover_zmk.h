// Functions that a ZMK module can define to do more with the strokes of qlover.

#pragma once

#include <stddef.h>
#include <stdint.h>

// Types a character that no key of the US layout types. By default, it is left out.
void qlover_type_character(uint32_t character);

// Runs a command of the dictionaries, such as `lookup` of `{PLOVER:lookup}`, which is cut off after
// 31 bytes. By default, it does nothing.
void qlover_run_command(const char *command);
