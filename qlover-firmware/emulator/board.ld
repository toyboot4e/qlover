/* The mps2 boards, whose memory at 0 stands in for the flash. */
MEMORY {
    FLASH : ORIGIN = 0x00000000, LENGTH = 4M
    RAM : ORIGIN = 0x20000000, LENGTH = 1M
}

SECTIONS {
    .text : { KEEP(*(.vectors)) *(.text*) *(.rodata*) } > FLASH
    .ARM.exidx : { __exidx_start = .; *(.ARM.exidx*) __exidx_end = .; } > FLASH
    _data_load = LOADADDR(.data);
    .data : { . = ALIGN(4); _data = .; *(.data*) . = ALIGN(4); _data_end = .; } > RAM AT > FLASH
    .bss (NOLOAD) : { . = ALIGN(4); _bss = .; *(.bss*) *(COMMON) . = ALIGN(4); _bss_end = .; } > RAM
    _stack_top = ORIGIN(RAM) + LENGTH(RAM);
    _stack_bottom = _stack_top - 64K;
    end = _bss_end;
}
