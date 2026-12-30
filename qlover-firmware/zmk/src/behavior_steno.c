#define DT_DRV_COMPAT qlover_behavior_steno

#include <string.h>

#include <drivers/behavior.h>
#include <zephyr/device.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/reboot.h>

#include <zmk/behavior.h>
#include <zmk/event_manager.h>
#include <zmk/events/endpoint_changed.h>
#include <zmk/events/keycode_state_changed.h>

#include <qlover.h>
#include <qlover_zmk.h>

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#if CONFIG_QLOVER_TABLE_ADDRESS == 0
extern const uint8_t qlover_table[], qlover_table_end[];
#define TABLE qlover_table
#define TABLE_SIZE ((size_t)(qlover_table_end - qlover_table))
#else
#define TABLE ((const uint8_t *)CONFIG_QLOVER_TABLE_ADDRESS)
#define TABLE_SIZE CONFIG_QLOVER_TABLE_MAX_SIZE
#endif

// Work of the engine.
struct job {
    bool reset;
    uint64_t held;
};

// Something to type. Commands are copied, as they last only during the callback.
struct output {
    qlover_kind_t kind;
    union {
        struct {
            uint8_t usage;
            uint8_t modifiers;
        };
        uint32_t character;
        char command[32];
    };
};

K_MSGQ_DEFINE(jobs, sizeof(struct job), 32, 8);
K_MSGQ_DEFINE(outputs, sizeof(struct output), 32, 4);

static uint8_t heap[CONFIG_QLOVER_HEAP_SIZE] __aligned(8);

// Whether the key that is going up or down is from a stroke.
static bool is_typing;

FUNC_NORETURN void qlover_panic(void) {
    LOG_ERR("qlover ran out of memory");
    sys_reboot(SYS_REBOOT_COLD);
}

__weak void qlover_type_character(uint32_t character) {
    LOG_WRN("no key types U+%04x", character);
}

__weak void qlover_run_command(const char *command) { LOG_DBG("command %s", command); }

static void type_next(struct k_work *work);
static K_WORK_DELAYABLE_DEFINE(typing, type_next);

static void set_key(const struct output *key, bool pressed) {
    is_typing = true;
    raise_zmk_keycode_state_changed((struct zmk_keycode_state_changed){
        .usage_page = HID_USAGE_KEY,
        .keycode = key->usage,
        .implicit_modifiers = key->modifiers,
        .state = pressed,
        .timestamp = k_uptime_get(),
    });
    is_typing = false;
}

// Types the output one report at a time, on the queue that ZMK raises its events on.
static void type_next(struct k_work *work) {
    static struct output current;
    static bool is_down;
    if (is_down) {
        set_key(&current, false);
        is_down = false;
    } else if (k_msgq_get(&outputs, &current, K_NO_WAIT) != 0) {
        return;
    } else {
        switch (current.kind) {
        case QLOVER_TAP:
            set_key(&current, true);
            is_down = true;
            break;
        case QLOVER_CHAR:
            qlover_type_character(current.character);
            break;
        case QLOVER_COMMAND:
            qlover_run_command(current.command);
            break;
        }
    }
    k_work_schedule(&typing, K_MSEC(CONFIG_QLOVER_KEY_INTERVAL_MS));
}

static void emit(void *context, const qlover_event_t *event) {
    struct output output = {.kind = event->kind};
    switch (event->kind) {
    case QLOVER_TAP:
        output.usage = event->usage;
        output.modifiers = event->modifiers;
        break;
    case QLOVER_CHAR:
        output.character = event->character;
        break;
    case QLOVER_COMMAND:
        memcpy(output.command, event->command, MIN(event->command_size, sizeof output.command - 1));
        break;
    }
    k_msgq_put(&outputs, &output, K_FOREVER);
    k_work_schedule(&typing, K_NO_WAIT);
}

// Runs the engine, which takes more stack than the queue of ZMK has.
static void run_engine(void *a, void *b, void *c) {
    qlover_status_t status = qlover_start(TABLE, TABLE_SIZE, heap, sizeof heap);
    if (status != QLOVER_OK) {
        LOG_ERR("the table of qlover does not load (%u)", status);
    }
    while (true) {
        struct job job;
        k_msgq_get(&jobs, &job, K_FOREVER);
        if (job.reset) {
            qlover_reset();
        } else {
            qlover_update(job.held, emit, NULL);
        }
    }
}

K_THREAD_DEFINE(qlover_thread, CONFIG_QLOVER_STACK_SIZE, run_engine, NULL, NULL, NULL,
                K_LOWEST_APPLICATION_THREAD_PRIO, 0, 0);

static uint64_t held;

static void add_job(struct job job) {
    if (k_msgq_put(&jobs, &job, K_NO_WAIT) != 0) {
        LOG_WRN("qlover is behind, and skips a key");
    }
}

static uint64_t keys_of(uint32_t param) {
    uint64_t keys = QLOVER_KEY(param & 0x3F);
    uint32_t second = param >> 8;
    return second == 0 ? keys : keys | QLOVER_KEY((second - 1) & 0x3F);
}

static int on_pressed(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    held |= keys_of(binding->param1);
    add_job((struct job){.held = held});
    return ZMK_BEHAVIOR_OPAQUE;
}

static int on_released(struct zmk_behavior_binding *binding,
                       struct zmk_behavior_binding_event event) {
    held &= ~keys_of(binding->param1);
    add_job((struct job){.held = held});
    return ZMK_BEHAVIOR_OPAQUE;
}

// Undo must not erase what other keys typed since the last stroke, or on another computer.
static int on_event(const zmk_event_t *event) {
    const struct zmk_keycode_state_changed *key = as_zmk_keycode_state_changed(event);
    bool is_other_key = key != NULL && key->state && !is_typing && !is_mod(key->usage_page, key->keycode);
    if (is_other_key || as_zmk_endpoint_changed(event) != NULL) {
        add_job((struct job){.reset = true});
    }
    return ZMK_EV_EVENT_BUBBLE;
}

ZMK_LISTENER(qlover, on_event);
ZMK_SUBSCRIPTION(qlover, zmk_keycode_state_changed);
ZMK_SUBSCRIPTION(qlover, zmk_endpoint_changed);

static const struct behavior_driver_api driver_api = {
    .binding_pressed = on_pressed,
    .binding_released = on_released,
};

BEHAVIOR_DT_INST_DEFINE(0, NULL, NULL, NULL, NULL, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_DEFAULT,
                        &driver_api);
