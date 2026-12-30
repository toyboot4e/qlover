// Steno keys for `&stn`, by the names of an English steno machine as in Plover HID. The system
// maps them to its own keys.

#pragma once

#define STN_S1 0
#define STN_TL 1
#define STN_KL 2
#define STN_PL 3
#define STN_WL 4
#define STN_HL 5
#define STN_RL 6
#define STN_A 7
#define STN_O 8
#define STN_ST1 9
#define STN_E 10
#define STN_U 11
#define STN_FR 12
#define STN_RR 13
#define STN_PR 14
#define STN_BR 15
#define STN_LR 16
#define STN_GR 17
#define STN_TR 18
#define STN_SR 19
#define STN_DR 20
#define STN_ZR 21
#define STN_N1 22
#define STN_S2 23
#define STN_ST2 24
#define STN_ST3 25
#define STN_ST4 26
#define STN_N2 27
#define STN_N3 28
#define STN_N4 29
#define STN_N5 30
#define STN_N6 31
#define STN_N7 32
#define STN_N8 33
#define STN_N9 34
#define STN_NA 35
#define STN_NB 36
#define STN_NC 37
// Keys without a name, `X1` to `X26`.
#define STN_X(n) (37 + (n))

// Two steno keys on one key, as in `&stn STN_BOTH(STN_TL, STN_KL)`.
#define STN_BOTH(a, b) ((a) | ((b) + 1) << 8)
