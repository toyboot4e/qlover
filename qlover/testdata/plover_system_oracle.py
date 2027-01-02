"""Prints the definition of Plover's English Stenotype system as JSON, for the differential tests.

Run it with the Plover sources in `PLOVER_SRC`. The modules are read on their own, without
importing Plover.
"""

import ast
import json
import os
import runpy

path = os.path.join(os.environ["PLOVER_SRC"], "plover", "system", "english_stenotype.py")
system = runpy.run_path(path)


def keys(value):
    return [value] if isinstance(value, str) else list(value)


def machine_keymap(name):
    return {key: keys(device) for key, device in system["KEYMAPS"][name].items()}


# The module of the machine imports the rest of Plover, so only its chart is read.
gemini_pr = os.path.join(os.environ["PLOVER_SRC"], "plover", "machine", "gemini_pr.py")
with open(gemini_pr) as f:
    gemini_chart = next(
        ast.literal_eval(node.value)
        for node in ast.parse(f.read()).body
        if isinstance(node, ast.Assign) and node.targets[0].id == "STENO_KEY_CHART"
    )

print(
    json.dumps(
        {
            "keys": list(system["KEYS"]),
            "implicit_hyphen_keys": list(system["IMPLICIT_HYPHEN_KEYS"]),
            "suffix_keys": list(system["SUFFIX_KEYS"]),
            "undo_stroke": system["UNDO_STROKE_STENO"],
            "plover_hid": machine_keymap("Plover HID"),
            "gemini_pr": machine_keymap("Gemini PR"),
            "gemini_pr_chart": list(gemini_chart),
            "keyboard": machine_keymap("Keyboard"),
            "tx-bolt": machine_keymap("TX Bolt"),
            "passport": machine_keymap("Passport"),
            # Plover has the keymap of TX Bolt for ProCAT too.
            "procat": machine_keymap("TX Bolt"),
            "stentura": machine_keymap("Stentura"),
        }
    )
)
