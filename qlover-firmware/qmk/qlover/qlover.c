#include QMK_KEYBOARD_H

#include <ch.h>

#include "../../include/qlover.h"
#include "qlover.h"

ASSERT_COMMUNITY_MODULES_MIN_API_VERSION(1, 0, 0);

// Memory of the engine. It takes about 20 KB with 10 undo levels and 100 KB with 100.
#ifndef QLOVER_HEAP_SIZE
#    define QLOVER_HEAP_SIZE (128 * 1024)
#endif

// Stack of the engine, which takes 3.5 KB of it, and of typing.
#ifndef QLOVER_STACK_SIZE
#    define QLOVER_STACK_SIZE (6 * 1024)
#endif

// Table that `qlover export` wrote, whose path `post_rules.mk` gives.
__asm__(".section .rodata.qlover_table, \"a\"\n"
        ".balign 4\n"
        ".global qlover_table, qlover_table_end\n"
        "qlover_table: .incbin \"" QLOVER_TABLE_PATH "\"\n"
        "qlover_table_end:\n"
        ".previous\n");
extern const uint8_t qlover_table[], qlover_table_end[];

static uint8_t  heap[QLOVER_HEAP_SIZE] __attribute__((aligned(8)));
static bool     is_on = false;
static uint64_t held  = 0;

static qlover_status_t status = QLOVER_NO_TABLE;

// Index in Plover HID of the steno keys from `QK_STENO_FUNCTION` on, or `NO_KEY`.
#define NO_KEY 0xFF
static const uint8_t key_indices[] = {
    // `Fn` and the number keys `#1` to `#6`.
    NO_KEY, 22, 27, 28, 29, 30, 31,
    // `S1-`, `S2-`, `T-`, `K-`, `P-`, `W-`, `H-`, `R-`, `A-`, `O-`.
    0, 23, 1, 2, 3, 4, 5, 6, 7, 8,
    // `*1`, `*2`, two keys that are reserved, the power key, `*3` and `*4`.
    9, 24, NO_KEY, NO_KEY, NO_KEY, 25, 26,
    // `-E`, `-U`, `-F`, `-R`, `-P`, `-B`, `-L`, `-G`, `-T`, `-S`, `-D`.
    10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
    // `#7` to `#C`, and `-Z`.
    32, 33, 34, 35, 36, 37, 21,
};
_Static_assert(sizeof key_indices == QK_STENO_ZR - QK_STENO_FUNCTION + 1, "the steno keys of QMK changed");

// Pairs of steno keys that `STN_S3` to `STN_EU` press.
static const uint16_t combined_keys[][2] = {
    {QK_STENO_S1, QK_STENO_S2}, {QK_STENO_TL, QK_STENO_KL}, {QK_STENO_PL, QK_STENO_WL}, {QK_STENO_HL, QK_STENO_RL}, {QK_STENO_FR, QK_STENO_RR}, {QK_STENO_PR, QK_STENO_BR}, {QK_STENO_LR, QK_STENO_GR}, {QK_STENO_TR, QK_STENO_SR}, {QK_STENO_DR, QK_STENO_ZR}, {QK_STENO_A, QK_STENO_O}, {QK_STENO_E, QK_STENO_U},
};

// Restarts the keyboard, as nothing can be typed without memory.
_Noreturn void qlover_panic(void) {
    soft_reset_keyboard();
    while (true) {
    }
}

__attribute__((weak)) void qlover_type_user(uint32_t character) {
#ifdef UNICODE_COMMON_ENABLE
    register_unicode(character);
#endif
}

__attribute__((weak)) void qlover_command_user(const char *command, size_t size) {}

static void emit(void *context, const qlover_event_t *event) {
    switch (event->kind) {
        case QLOVER_TAP:
            // The bits of the left modifiers are the same in keycodes.
            tap_code16((uint16_t)event->modifiers << 8 | event->usage);
            break;
        case QLOVER_CHAR:
            qlover_type_user(event->character);
            break;
        case QLOVER_COMMAND:
            qlover_command_user((const char *)event->command, event->command_size);
            break;
    }
}

bool qlover_is_on(void) {
    return is_on;
}

// Work of the engine.
typedef enum { START, RESET, UPDATE } job_t;

static THD_WORKING_AREA(stack, QLOVER_STACK_SIZE);

static THD_FUNCTION(engine_thread, job) {
    switch ((job_t)(uintptr_t)job) {
        case START:
            status = qlover_start(qlover_table, qlover_table_end - qlover_table, heap, sizeof heap);
            break;
        case RESET:
            qlover_reset();
            break;
        case UPDATE:
            qlover_update(held, emit, NULL);
            break;
    }
}

// Runs the engine and waits for it. It has a thread because the stack of QMK is too small: on the
// RP2040, that is in a bank of 4 KB.
static void run(job_t job) {
    thread_t *thread = chThdCreateStatic(stack, sizeof stack, NORMALPRIO, engine_thread, (void *)(uintptr_t)job);
    chThdWait(thread);
}

void qlover_set_on(bool on) {
    is_on = on && status == QLOVER_OK;
    held  = 0;
    run(RESET);
}

void keyboard_post_init_qlover(void) {
    keyboard_post_init_qlover_kb();
    run(START);
    is_on = status == QLOVER_OK;
    if (!is_on) {
        dprintf("qlover: the table does not load (%u)\n", status);
    }
}

// Returns the keys in Plover HID of a steno key, or 0 for others.
static uint64_t steno_keys(uint16_t keycode) {
    if (QK_STENO_FUNCTION <= keycode && keycode <= QK_STENO_ZR) {
        uint8_t index = key_indices[keycode - QK_STENO_FUNCTION];
        return index == NO_KEY ? 0 : QLOVER_KEY(index);
    }
    if (QK_STENO_X1 <= keycode && keycode <= QK_STENO_X26) {
        return QLOVER_KEY(38 + keycode - QK_STENO_X1);
    }
    if (QK_STENO_S3 <= keycode && keycode <= QK_STENO_EU) {
        const uint16_t *keys = combined_keys[keycode - QK_STENO_S3];
        return steno_keys(keys[0]) | steno_keys(keys[1]);
    }
    return 0;
}

bool process_record_qlover(uint16_t keycode, keyrecord_t *record) {
    if (!process_record_qlover_kb(keycode, record)) {
        return false;
    }
    bool pressed = record->event.pressed;
    switch (keycode) {
        case QLOVER_ON:
        case QLOVER_OFF:
        case QLOVER_TOGGLE:
            if (pressed) {
                qlover_set_on(keycode == QLOVER_ON || (keycode == QLOVER_TOGGLE && !is_on));
            }
            return false;
    }
    if (!is_on) {
        return true;
    }
    uint64_t keys = steno_keys(keycode);
    if (keys != 0) {
        held = pressed ? held | keys : held & ~keys;
        run(UPDATE);
        return false;
    }
    // Undo must not erase what other keys typed since the last stroke.
    if (pressed && keycode <= QK_MODS_MAX && !IS_MODIFIER_KEYCODE(keycode) && keycode > KC_TRNS) {
        run(RESET);
    }
    return true;
}
