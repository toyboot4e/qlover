// Steno engine of qlover on a QMK keyboard.

#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Returns whether the keyboard translates strokes, rather than leaving the steno keys to QMK.
bool qlover_is_on(void);

// Starts or stops translating strokes on the keyboard.
void qlover_set_on(bool on);

// Types a character that no key of the US layout types. By default, it goes to the Unicode input
// of QMK if that is on, and is left out otherwise.
void qlover_type_user(uint32_t character);

// Runs a command of the dictionaries, such as `lookup` of `{PLOVER:lookup}`. By default, it does
// nothing.
void qlover_command_user(const char *command, size_t size);
