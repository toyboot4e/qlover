// Types random chords through the engine and prints the events, on an emulated keyboard or on the
// computer, so that the two can be compared.

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "qlover.h"

extern const uint8_t table[], table_end[];

static uint8_t heap[HEAP_SIZE] __attribute__((aligned(8)));

// Value of the bytes of the heap that were never used.
#define UNUSED 0xA5

_Noreturn void qlover_panic(void) {
    puts("panic");
    exit(1);
}

static void emit(void *context, const qlover_event_t *event) {
    (void)context;
    switch (event->kind) {
        case QLOVER_TAP:
            printf(" %02x+%x", event->usage, event->modifiers);
            break;
        case QLOVER_CHAR:
            printf(" U+%04" PRIX32, event->character);
            break;
        case QLOVER_COMMAND:
            printf(" {%.*s}", (int)event->command_size, (const char *)event->command);
            break;
    }
}

int main(void) {
    memset(heap, UNUSED, sizeof heap);
    qlover_status_t status = qlover_start(table, (size_t)(table_end - table), heap, sizeof heap);
    if (status != QLOVER_OK) {
        printf("status %d\n", status);
        return 1;
    }
    uint32_t random = 1;
    for (int i = 0; i < STROKES; i++) {
        uint64_t keys = 0;
        // Few keys make strokes that dictionaries have.
        for (int n = 0; n < 1 + i % 5; n++) {
            random = random * 1103515245 + 12345;
            keys |= QLOVER_KEY((random >> 16) % 24);
        }
        printf("%d:", i);
        qlover_update(keys, emit, NULL);
        qlover_update(0, emit, NULL);
        putchar('\n');
    }
    size_t used = sizeof heap;
    while (used > 0 && heap[used - 1] == UNUSED) {
        used--;
    }
    fprintf(stderr, "heap: %zu bytes\n", used);
    return 0;
}
