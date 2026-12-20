"""Answers JSON string lines, each the argument of a `{=…}` meta, with the pattern and two texts
that Plover's `meta_if_next_matches` reads from it, or `null` where it fails.

Run it with the Plover sources in `PLOVER_SRC`. The meta module is read on its own, with a
stand-in for `plover.formatting`, so that Plover is not imported.
"""

import json
import os
import runpy
import sys
import types


class LookAhead:
    def __init__(self, pattern, action1, action2):
        self.parts = [pattern, action1.text, action2.text]


class Context:
    def new_action(self):
        return types.SimpleNamespace(text=None)


formatting = types.ModuleType("plover.formatting")
formatting._LookAheadAction = LookAhead
plover = types.ModuleType("plover")
plover.formatting = formatting
sys.modules["plover"] = plover
sys.modules["plover.formatting"] = formatting

path = os.path.join(os.environ["PLOVER_SRC"], "plover", "meta", "conditional.py")
meta_if_next_matches = runpy.run_path(path)["meta_if_next_matches"]

for line in sys.stdin:
    try:
        parts = meta_if_next_matches(Context(), json.loads(line)).parts
    except ValueError:
        parts = None
    print(json.dumps(parts), flush=True)
