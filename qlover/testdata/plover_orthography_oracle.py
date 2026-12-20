"""Answers `<word>\t<suffix>` lines with Plover's `add_suffix` and its English word list, for the
differential tests.

Run it with the Plover sources in `PLOVER_SRC`. Plover's orthography module and English system
are read on their own, with a stand-in for `plover.system`, so that Plover is not imported.
"""

import os
import re
import runpy
import sys
import types

src = os.environ["PLOVER_SRC"]
english = runpy.run_path(os.path.join(src, "plover", "system", "english_stenotype.py"))
with open(os.path.join(src, "plover", "assets", english["ORTHOGRAPHY_WORDLIST"]), encoding="utf-8") as f:
    fields = f.read().split()

system = types.ModuleType("plover.system")
system.ORTHOGRAPHY_RULES = [
    (re.compile(pattern, re.IGNORECASE), replacement)
    for pattern, replacement in english["ORTHOGRAPHY_RULES"]
]
system.ORTHOGRAPHY_RULES_ALIASES = dict(english["ORTHOGRAPHY_RULES_ALIASES"])
system.ORTHOGRAPHY_WORDS = dict(zip(fields[::2], map(int, fields[1::2])))
plover = types.ModuleType("plover")
plover.system = system
sys.modules["plover"] = plover
sys.modules["plover.system"] = system

add_suffix = runpy.run_path(os.path.join(src, "plover", "orthography.py"))["add_suffix"]

for line in sys.stdin:
    word, suffix = line.rstrip("\n").split("\t")
    print(add_suffix(word, suffix), flush=True)
