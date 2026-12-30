// Steno engine of qlover for the firmware of keyboards.
//
// There is one engine. Only one thread may call these functions, and not from an interrupt.

#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// Result of qlover_start.
//
// The size of enums differs among firmwares, so the types are not enums.
typedef uint8_t qlover_status_t;
enum {
    QLOVER_OK = 0,
    // The bytes are not a table of `qlover export`.
    QLOVER_NO_TABLE = 1,
    // The table is of a qlover that does not fit this library.
    QLOVER_VERSION = 2,
    QLOVER_DAMAGED = 3,
};

// What to do.
typedef uint8_t qlover_kind_t;
enum {
    // Press and release the key `usage` with `modifiers`.
    QLOVER_TAP = 0,
    // Type `character`, which has no key.
    QLOVER_CHAR = 1,
    // Run `command`, such as `lookup` of `{PLOVER:lookup}`.
    QLOVER_COMMAND = 2,
};

typedef struct {
    qlover_kind_t kind;
    // Usage in the keyboard page of USB HID.
    uint8_t usage;
    // Modifiers as in the first byte of a boot keyboard report.
    uint8_t modifiers;
    // Unicode code point.
    uint32_t character;
    // UTF-8 without a zero at the end, valid until the callback returns.
    const uint8_t *command;
    size_t command_size;
} qlover_event_t;

// Takes what to do for a stroke, in order. It must not call the functions below.
typedef void (*qlover_emit_t)(void *context, const qlover_event_t *event);

// Starts the engine, or starts it over.
//
// The table must stay in place, and `table_size` may be larger than it is. The engine allocates
// only from `heap`, which nothing else may use.
qlover_status_t qlover_start(const uint8_t *table, size_t table_size, uint8_t *heap, size_t heap_size);

// Forgets the keys held and the text typed, so that undo erases nothing that other keys typed.
void qlover_reset(void);

// Takes the steno keys held now. Once a chord is complete, it calls `emit`.
//
// The keys are bits as in the reports of Plover HID: QLOVER_KEY(0) is `S1-`.
void qlover_update(uint64_t held, qlover_emit_t emit, void *context);

// Translates a complete chord, for a firmware that detects chords by itself.
void qlover_chord(uint64_t keys, qlover_emit_t emit, void *context);

// For the firmware to define: handles an error that the engine cannot go on from, such as a full
// heap. It must not return.
_Noreturn void qlover_panic(void);

// Bit of the key with an index in Plover HID.
#define QLOVER_KEY(index) (UINT64_C(1) << (63 - (index)))

#ifdef __cplusplus
}
#endif
