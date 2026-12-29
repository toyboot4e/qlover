"""Answers `<word>\t<suffix>` lines with Plover's `add_suffix` and its English word list, for the
differential tests.

Run it with the Plover sources in `PLOVER_SRC`. Plover's orthography module is read on its own, with a
stand-in for `plover.system` that has the rules of the test system, so that Plover is not imported.
"""

import os
import runpy
import sys
import types

from test_orthography import ALIASES, RULES, WORD_LIST

src = os.environ["PLOVER_SRC"]
with open(os.path.join(src, "plover", "assets", WORD_LIST), encoding="utf-8") as f:
    fields = f.read().split()

system = types.ModuleType("plover.system")
system.ORTHOGRAPHY_RULES = RULES
system.ORTHOGRAPHY_RULES_ALIASES = ALIASES
system.ORTHOGRAPHY_WORDS = dict(zip(fields[::2], map(int, fields[1::2])))
plover = types.ModuleType("plover")
plover.system = system
sys.modules["plover"] = plover
sys.modules["plover.system"] = system

add_suffix = runpy.run_path(os.path.join(src, "plover", "orthography.py"))["add_suffix"]

for line in sys.stdin:
    word, suffix = line.rstrip("\n").split("\t")
    print(add_suffix(word, suffix), flush=True)
