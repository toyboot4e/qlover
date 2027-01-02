# Keys

How a key press becomes text, and what the keys are called on the way.

```mermaid
flowchart TD
    subgraph P1["Keyboard"]
        KB1["Key event"] --> KB2["Keyboard keys<br/>q, a, space, …"]
    end
    subgraph P2["Gemini PR"]
        GEM1["6-byte packet"] --> GEM2["Gemini PR keys<br/>S1-, T-, Fn, …"]
    end
    subgraph P3["Plover HID"]
        HID1["64-bit report"] --> HID2["Plover HID keys<br/>S1-, T-, X1, …"]
    end
    subgraph P4["TX Bolt, Passport, ProCAT, Stentura"]
        SER1["Packet"] --> SER2["Keys of the protocol<br/>S-, T-, …"]
    end

    KB2 --> KEYMAP
    GEM2 --> KEYMAP
    HID2 --> KEYMAP
    SER2 --> KEYMAP

    SYSTEM["Keymap of the system"] -.->|defaults| KEYMAP
    USER["Your changes"] -.->|on top| KEYMAP

    KEYMAP["Keymap of the machine"] --> STENO["Steno keys<br/>S-, T-, …"]
    STENO --> STROKE["Stroke"]
    STROKE --> OUTLINE["Outline"]
    OUTLINE -->|dictionaries| TRANS["Translation"]
    TRANS -->|formatting| TEXT["Typed text"]
```

- **Device keys** are the keys of a machine, each kind with its own names, as below. The keymap of the machine tells which steno key each one presses.
- **Plover HID keys** are the 64 bits of a Plover HID report. 38 of them have names, after the places of the keys on a steno machine, and the others are `X1` to `X26`. A system has one keymap, for these keys. Most keys of the other machines stand for one or more of them and press the same steno key by default, where Plover has a keymap for each machine. The rest press nothing by default.
- **Your changes** are in the `keymap` of the [configuration](config.md), for each system and machine.
- **Steno keys** are the keys that a system defines, and that its strokes and dictionaries are written with. In the keymap of English, `S1-` and `S2-` both press `S-`.
- A **stroke** is the steno keys pressed together, and an **outline** is one or more strokes in a row.

## Keyboard

Each key stands for the Plover HID key below it, unless a keymap changes it. The keys are those at these places of a US keyboard, whatever the layout.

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

The other letters and signs do nothing while strokes are typed, unless the `keymap` of the configuration uses them. It names the keys as above, in lowercase, and the space bar as `space`.

The space bar types a space unless the `keymap` uses it. In the chord mode `arpeggiate`, it only completes strokes.

## Gemini PR

A packet has a chord in six bytes, with a key for each bit but the highest, which only the first byte has set:

| Byte | Bit 6 | Bit 5 | Bit 4 | Bit 3 | Bit 2 | Bit 1  | Bit 0  |
|------|-------|-------|-------|-------|-------|--------|--------|
| 1    | `Fn`  | `#1`  | `#2`  | `#3`  | `#4`  | `#5`   | `#6`   |
| 2    | `S1-` | `S2-` | `T-`  | `K-`  | `P-`  | `W-`   | `H-`   |
| 3    | `R-`  | `A-`  | `O-`  | `*1`  | `*2`  | `res1` | `res2` |
| 4    | `pwr` | `*3`  | `*4`  | `-E`  | `-U`  | `-F`   | `-R`   |
| 5    | `-P`  | `-B`  | `-L`  | `-G`  | `-T`  | `-S`   | `-D`   |
| 6    | `#7`  | `#8`  | `#9`  | `#A`  | `#B`  | `#C`   | `-Z`   |

Each key stands for the Plover HID key of the same name. Plover HID has no `Fn`, `pwr`, `res1` and `res2`, so only the `keymap` of the configuration can use them.

## Plover HID

A report has the keys held at the time in eight bytes, after the report ID `0x50`, with a key for each bit:

| Byte | Bit 7 | Bit 6 | Bit 5 | Bit 4 | Bit 3 | Bit 2 | Bit 1 | Bit 0 |
|------|-------|-------|-------|-------|-------|-------|-------|-------|
| 1    | `S1-` | `T-`  | `K-`  | `P-`  | `W-`  | `H-`  | `R-`  | `A-`  |
| 2    | `O-`  | `*1`  | `-E`  | `-U`  | `-F`  | `-R`  | `-P`  | `-B`  |
| 3    | `-L`  | `-G`  | `-T`  | `-S`  | `-D`  | `-Z`  | `#1`  | `S2-` |
| 4    | `*2`  | `*3`  | `*4`  | `#2`  | `#3`  | `#4`  | `#5`  | `#6`  |
| 5    | `#7`  | `#8`  | `#9`  | `#A`  | `#B`  | `#C`  | `X1`  | `X2`  |
| 6    | `X3`  | `X4`  | `X5`  | `X6`  | `X7`  | `X8`  | `X9`  | `X10` |
| 7    | `X11` | `X12` | `X13` | `X14` | `X15` | `X16` | `X17` | `X18` |
| 8    | `X19` | `X20` | `X21` | `X22` | `X23` | `X24` | `X25` | `X26` |

Qlover reads the bytes as one 64-bit number, the first byte highest, so `S1-` is bit 63 and `X26` is bit 0. `X1` to `X26` are for the keys that a device has beyond those of a steno machine. Only a Plover HID device can send them.

## TX Bolt, ProCAT and Stentura

These have one key each for `#`, `S-` and `*`, which stands for all the Plover HID keys of that name, such as `S1-` and `S2-`. The others have the names of Plover HID: `T-`, `K-`, `P-`, `W-`, `H-`, `R-`, `A-`, `O-`, `-E`, `-U`, `-F`, `-R`, `-P`, `-B`, `-L`, `-G`, `-T`, `-S`, `-D` and `-Z`.

Stentura also has the stenomark `^`, which only the `keymap` of the configuration can use.

## Passport

Each key has a letter or a sign, and stands for the Plover HID key below it:

```text
 S   T   P   H   ~   F   N   L   Y   D
S1- T-  P-  H-  *1  -F  -P  -L  -T  -D

 C   K   W   R   *   Q   B   G   X   Z
S2- K-  W-  R-  *2  -R  -B  -G  -S  -Z

         A   O       E   U
         A-  O-      -E  -U
```

`~` stands for `*3` too, `*` for `*4` too, and `#` for `#1` to `#C`. Plover HID has no `!`, `^` and `+`, so only the `keymap` of the configuration can use them.
