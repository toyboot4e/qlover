    .section .rodata.qlover_table, "a"
    .balign 4
    .global qlover_table, qlover_table_end
qlover_table:
    .incbin QLOVER_TABLE_PATH
qlover_table_end:
