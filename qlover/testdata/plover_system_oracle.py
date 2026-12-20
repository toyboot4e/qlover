"""Prints the definition of Plover's English Stenotype system as JSON, for the differential tests.

Run it with the Plover sources in `PLOVER_SRC`. The system module is read on its own, without
importing Plover.
"""

import json
import os
import runpy

path = os.path.join(os.environ["PLOVER_SRC"], "plover", "system", "english_stenotype.py")
system = runpy.run_path(path)


def keys(value):
    return [value] if isinstance(value, str) else list(value)


print(
    json.dumps(
        {
            "keys": list(system["KEYS"]),
            "implicit_hyphen_keys": list(system["IMPLICIT_HYPHEN_KEYS"]),
            "suffix_keys": list(system["SUFFIX_KEYS"]),
            "undo_stroke": system["UNDO_STROKE_STENO"],
            "plover_hid": {
                key: keys(device_keys)
                for key, device_keys in system["KEYMAPS"]["Plover HID"].items()
            },
            "orthography_rules": [list(rule) for rule in system["ORTHOGRAPHY_RULES"]],
        }
    )
)
