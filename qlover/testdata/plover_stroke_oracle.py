"""Answers stroke queries with plover_stroke, one per line, for the differential tests.

Each query is `<kind> <arg>`, answered with `<mask> <canonical notation>` or `error`:

- `int <mask>`: the stroke of a bitmask.
- `steno <notation>`: the stroke of a notation, without digits.
- `digits <notation>`: the stroke of a notation with Plover's English digits.
"""

import sys

from plover_stroke import BaseStroke

KEYS = (
    "#",
    "S-", "T-", "K-", "P-", "W-", "H-", "R-",
    "A-", "O-",
    "*",
    "-E", "-U",
    "-F", "-R", "-P", "-B", "-L", "-G", "-T", "-S", "-D", "-Z",
)  # fmt: skip

IMPLICIT_HYPHEN_KEYS = ("A-", "O-", "*", "-E", "-U")

NUMBERS = {
    "S-": "1-",
    "T-": "2-",
    "P-": "3-",
    "H-": "4-",
    "A-": "5-",
    "O-": "0-",
    "-F": "-6",
    "-P": "-7",
    "-L": "-8",
    "-T": "-9",
}


class Stroke(BaseStroke):
    pass


class DigitStroke(BaseStroke):
    pass


Stroke.setup(KEYS, IMPLICIT_HYPHEN_KEYS)
DigitStroke.setup(KEYS, IMPLICIT_HYPHEN_KEYS, number_key="#", numbers=NUMBERS)


def answer(kind, arg):
    if kind == "int":
        stroke = Stroke.from_integer(int(arg))
    elif kind == "steno":
        stroke = Stroke.from_steno(arg)
    elif kind == "digits":
        stroke = DigitStroke.from_steno(arg)
    else:
        raise ValueError(kind)
    return f"{int(stroke)} {Stroke.from_integer(int(stroke))}"


for line in sys.stdin:
    kind, _, arg = line.rstrip("\n").partition(" ")
    try:
        out = answer(kind, arg)
    except ValueError:
        out = "error"
    print(out, flush=True)
