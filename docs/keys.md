# Keys

How a key press becomes text, and what the keys are called on the way.

```mermaid
flowchart TD
    subgraph P1["Keyboard"]
        KB1["Key event"] --> KB2["Keyboard keys<br/>Q, A, W, …"]
    end
    subgraph P2["Gemini PR"]
        GEM1["6-byte packet"] --> GEM2["Gemini PR keys<br/>S1-, S2-, T-, Fn, …"]
    end
    subgraph P3["Plover HID"]
        HID1["64-bit report"]
    end

    COMMON["Plover HID keys<br/>S1-, S2-, T-, X1, …"]

    KB2 -->|convert| COMMON
    GEM2 -->|convert| COMMON
    HID1 --> COMMON

    COMMON -->|keymap of the system| STENO["Steno keys<br/>S-, T-, …"]
    STENO --> STROKE["Stroke"]
    STROKE --> OUTLINE["Outline"]
    OUTLINE -->|dictionaries| TRANS["Translation"]
    TRANS -->|formatting| TEXT["Typed text"]
```

- **Plover HID keys** are the 64 bits of a Plover HID report. The other machines are converted to them, so a system needs one keymap for all machines, where Plover has one for each. 38 of them have names, after the places of the keys on a steno machine, and the others are `X1` to `X26`.
- **Steno keys** are the keys that a system defines, and that its strokes and dictionaries are written with. The keymap of the system tells which Plover HID keys press each one. In English, `S1-` and `S2-` both press `S-`.
- A **stroke** is the steno keys pressed together, and an **outline** is one or more strokes in a row.

## Keyboard

Each key stands for the Plover HID key below it. The keys are those at these places of a US keyboard, whatever the layout.

```text
 1   2   3   4   5   6   7   8   9   0   -   =
#1  #2  #3  #4  #5  #6  #7  #8  #9  #A  #B  #C

 Q   W   E   R   T   Y   U   I   O   P   [
S1- T-  P-  H-  *1  *3  -F  -P  -L  -T  -D

 A   S   D   F   G   H   J   K   L   ;   '
S2- K-  W-  R-  *2  *4  -R  -B  -G  -S  -Z

         C   V       N   M
         A-  O-      -E  -U
```

The other letters and signs do nothing while strokes are typed, and no system can use them.

## Gemini PR

A packet has a chord in six bytes, with a key for each bit but the highest, which only the first byte has set:

| Byte | Bit 6 | Bit 5 | Bit 4 | Bit 3 | Bit 2 | Bit 1 | Bit 0 |
|------|-------|-------|-------|-------|-------|-------|-------|
| 1    | `Fn`  | `#1`  | `#2`  | `#3`  | `#4`  | `#5`  | `#6`  |
| 2    | `S1-` | `S2-` | `T-`  | `K-`  | `P-`  | `W-`  | `H-`  |
| 3    | `R-`  | `A-`  | `O-`  | `*1`  | `*2`  | `res1` | `res2` |
| 4    | `pwr` | `*3`  | `*4`  | `-E`  | `-U`  | `-F`  | `-R`  |
| 5    | `-P`  | `-B`  | `-L`  | `-G`  | `-T`  | `-S`  | `-D`  |
| 6    | `#7`  | `#8`  | `#9`  | `#A`  | `#B`  | `#C`  | `-Z`  |

Each key stands for the Plover HID key of the same name. Plover HID has no `Fn`, `pwr`, `res1` and `res2`, so no system can use them.
