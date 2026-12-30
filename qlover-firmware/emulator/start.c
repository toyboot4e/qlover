// Start of the Cortex-M boards that QEMU emulates.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern uint32_t _stack_top, _stack_bottom, _data_load, _data, _data_end, _bss, _bss_end;
extern void initialise_monitor_handles(void);
int main(void);

// Value of the words of the stack that were never used.
#define UNUSED 0xA5A5A5A5

static void print_stack(void) {
    uint32_t *at = &_stack_bottom;
    while (*at == UNUSED) {
        at++;
    }
    fprintf(stderr, "stack: %u bytes\n", (unsigned)((&_stack_top - at) * sizeof *at));
}

_Noreturn static void reset(void) {
    memcpy(&_data, &_data_load, (size_t)((char *)&_data_end - (char *)&_data));
    memset(&_bss, 0, (size_t)((char *)&_bss_end - (char *)&_bss));
    const uint32_t *here = __builtin_frame_address(0);
    for (uint32_t *at = &_stack_bottom; at < here - 64; at++) {
        *at = UNUSED;
    }
#ifdef __ARM_FP
    // Gives access to the floating-point unit, which is off at first.
    *(volatile uint32_t *)0xE000ED88 |= 0xFu << 20;
    __asm__ volatile("dsb\nisb");
#endif
    initialise_monitor_handles();
    int status = main();
    print_stack();
    exit(status);
}

_Noreturn static void fault(void) {
    puts("fault");
    exit(1);
}

__attribute__((section(".vectors"), used)) static const void *vectors[16] = {
    &_stack_top, reset, fault, fault, fault, fault, fault,
};
