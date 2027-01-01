// Uni v4 that `examples/uni-v4-test.rs` tests over raw HID. Without the test, it types as usual.

#include QMK_KEYBOARD_H

#include <ch.h>

#include "raw_hid.h"

bool qlover_is_on(void);
void qlover_set_on(bool on);

extern const uint8_t qlover_table[], qlover_table_end[];

const uint16_t PROGMEM keymaps[][MATRIX_ROWS][MATRIX_COLS] = {
    [0] = LAYOUT(
        STN_S1, STN_TL, STN_PL, STN_HL, STN_ST1, STN_ST3, STN_FR, STN_PR, STN_LR, STN_TR, STN_DR,
        STN_S2, STN_KL, STN_WL, STN_RL, STN_ST2, STN_ST4, STN_RR, STN_BR, STN_GR, STN_SR, STN_ZR,
                        STN_N1, STN_A,  STN_O,   STN_E,   STN_U,  STN_N2),
};

#define BUTTONS 28

// Returns the place in the matrix of a button, counted from the top left.
static keypos_t button_position(uint8_t button) {
    if (button < 22) {
        return (keypos_t){.row = button / 11, .col = button % 11};
    }
    return (keypos_t){.row = 2, .col = button - 20};
}

// What the keyboard would have done, which the test reads.
typedef struct PACKED {
    // `T` for a key, `M` for modifiers alone, `C` for a character, and `P` for a command.
    uint8_t  kind;
    uint8_t  modifiers;
    // Usage, code point, or the lower bits of a hash.
    uint16_t low;
    uint8_t  high;
} output_t;

#define OUTPUTS_PER_REPORT 5
#define MAX_OUTPUTS 1024

static output_t outputs[MAX_OUTPUTS];
// Counts those beyond the maximum too, so that the test notices.
static uint16_t output_count = 0;

static bool           is_capturing = false;
static host_driver_t *usb_driver;
static host_driver_t  capturing_driver;

static uint8_t held_keys[32];
static uint8_t held_modifiers = 0;
static uint8_t lone_modifiers = 0;

static void record_output(uint8_t kind, uint8_t modifiers, uint32_t value) {
    if (output_count < MAX_OUTPUTS) {
        outputs[output_count] = (output_t){.kind = kind, .modifiers = modifiers, .low = value, .high = value >> 16};
    }
    if (output_count < UINT16_MAX) {
        output_count++;
    }
}

static void capture(uint8_t modifiers, const uint8_t keys[32]) {
    for (uint16_t usage = 0; usage < 256; usage++) {
        uint8_t bit = 1 << (usage % 8);
        if (keys[usage / 8] & ~held_keys[usage / 8] & bit) {
            record_output('T', modifiers, usage);
            lone_modifiers = 0;
        }
    }
    if (modifiers & ~held_modifiers) {
        bool has_key = false;
        for (uint8_t i = 0; i < 32; i++) {
            has_key |= keys[i] != 0;
        }
        if (!has_key) {
            lone_modifiers = modifiers;
        }
    }
    if (modifiers == 0 && lone_modifiers != 0) {
        record_output('M', lone_modifiers, 0);
        lone_modifiers = 0;
    }
    memcpy(held_keys, keys, sizeof held_keys);
    held_modifiers = modifiers;
}

static void capture_keyboard(report_keyboard_t *report) {
    uint8_t keys[32] = {0};
    for (uint8_t i = 0; i < KEYBOARD_REPORT_KEYS; i++) {
        if (report->keys[i] != 0) {
            keys[report->keys[i] / 8] |= 1 << (report->keys[i] % 8);
        }
    }
    capture(report->mods, keys);
}

static void capture_nkro(report_nkro_t *report) {
    uint8_t keys[32] = {0};
    memcpy(keys, report->bits, sizeof report->bits);
    capture(report->mods, keys);
}

void qlover_type_user(uint32_t character) {
    if (is_capturing) {
        record_output('C', 0, character);
    }
}

void qlover_command_user(const char *command, size_t size) {
    if (!is_capturing) {
        return;
    }
    uint32_t hash = 2166136261;
    for (size_t i = 0; i < size; i++) {
        hash = (hash ^ (uint8_t)command[i]) * 16777619;
    }
    record_output('P', 0, hash & 0xFFFFFF);
}

static void set_capturing(bool on) {
    if (on && !is_capturing) {
        usb_driver                     = host_get_driver();
        capturing_driver               = *usb_driver;
        capturing_driver.send_keyboard = capture_keyboard;
        capturing_driver.send_nkro     = capture_nkro;
        host_set_driver(&capturing_driver);
    } else if (!on && is_capturing) {
        host_set_driver(usb_driver);
    }
    is_capturing = on;
    output_count = 0;
}

static void write_u32(uint8_t *to, uint32_t value) {
    memcpy(to, &value, sizeof value);
}

// Takes a command of the test, whose first byte comes back in the answer.
void raw_hid_receive(uint8_t *data, uint8_t length) {
    uint8_t answer[32] = {data[0]};
    switch (data[0]) {
        // Tells about the firmware.
        case 'I':
            memcpy(&answer[1], "QLV1", 4);
            answer[5] = qlover_is_on();
            write_u32(&answer[6], qlover_table_end - qlover_table);
            break;
        // Records what would be typed, or types it again.
        case 'C':
            set_capturing(data[1]);
            break;
        // Turns the engine on or off, which starts a new text.
        case 'E':
            qlover_set_on(data[1]);
            answer[1] = qlover_is_on();
            break;
        // Presses buttons, or releases those with the highest bit.
        case 'A': {
            output_count      = 0;
            systime_t started = chVTGetSystemTime();
            for (uint8_t i = 0; i < data[1] && i < length - 2; i++) {
                uint8_t  button   = data[i + 2] & 0x7F;
                bool     pressed  = !(data[i + 2] & 0x80);
                keypos_t position = button_position(button);
                if (button < BUTTONS) {
                    action_exec(MAKE_KEYEVENT(position.row, position.col, pressed));
                }
            }
            write_u32(&answer[1], TIME_I2US(chVTTimeElapsedSinceX(started)));
            memcpy(&answer[5], &output_count, sizeof output_count);
            bool is_held = held_modifiers != 0;
            for (uint8_t i = 0; i < sizeof held_keys; i++) {
                is_held |= held_keys[i] != 0;
            }
            answer[7] = is_held;
            break;
        }
        // Tells the recorded outputs from an index on.
        case 'O': {
            uint16_t start;
            memcpy(&start, &data[1], sizeof start);
            for (uint8_t i = 0; i < OUTPUTS_PER_REPORT && start + i < MAX_OUTPUTS; i++) {
                memcpy(&answer[1 + i * sizeof(output_t)], &outputs[start + i], sizeof(output_t));
            }
            break;
        }
        // Tells which buttons someone holds.
        case 'M': {
            uint32_t held = 0;
            for (uint8_t button = 0; button < BUTTONS; button++) {
                keypos_t position = button_position(button);
                if (matrix_is_on(position.row, position.col)) {
                    held |= UINT32_C(1) << button;
                }
            }
            write_u32(&answer[1], held);
            break;
        }
        case 'R':
            soft_reset_keyboard();
            return;
        case 'B':
            reset_keyboard();
            return;
        default:
            answer[0] = 0;
    }
    raw_hid_send(answer, sizeof answer);
}
