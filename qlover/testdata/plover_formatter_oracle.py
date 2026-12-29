"""Answers translation queries with Plover's translator and formatter, for the differential tests.

Run it with the Python of `PLOVER_STROKE_PYTHON` and the Plover sources in `PLOVER_SRC`. Each
query is a JSON object of `entries`, a Plover JSON dictionary, and `strokes`, in steno notation.
The answer is a JSON list with the output of each stroke, `[["b", 3], ["s", "text"], ["c", "combo"],
["e", "command"]]`, or `"error"` if Plover raises. With `words` set, each stroke answers with the last
words that Plover's suggestions window looks up instead.

The English system runs with the orthography rules of the test system and without a word list, and
undo with no history does nothing, as in qlover.
"""

import ast
import configparser
import importlib
import json
import os
import re
import sys

from plover_stubs import PLOVER_SRC
from test_orthography import ALIASES, RULES

# isort: split

from plover import system  # noqa: E402
from plover.formatting import Formatter, RetroFormatter  # noqa: E402
from plover.registry import registry  # noqa: E402
from plover.steno import Stroke, normalize_steno  # noqa: E402
from plover.steno_dictionary import StenoDictionary  # noqa: E402
from plover.translation import Translator  # noqa: E402

setup_cfg = configparser.ConfigParser()
setup_cfg.read(os.path.join(PLOVER_SRC, "setup.cfg"))
entry_points = setup_cfg["options.entry_points"]
for kind in ("meta", "macro", "system"):
    for line in entry_points[f"plover.{kind}"].strip().splitlines():
        name, target = (s.strip() for s in line.split("=", 1))
        module, _, attr = target.partition(":")
        obj = importlib.import_module(module)
        if attr:
            obj = getattr(obj, attr)
        registry.register_plugin(kind, name, obj)


def undo(translator, stroke, cmdline):
    for t in reversed(translator.get_state().translations):
        translator.untranslate_translation(t)
        if t.has_undo():
            return


registry.register_plugin("macro", "undo", undo)
system.setup("English Stenotype")
system.ORTHOGRAPHY_RULES = RULES
system.ORTHOGRAPHY_RULES_ALIASES = ALIASES
system.ORTHOGRAPHY_WORDS = {}


# The module of the suggestions window needs Qt, so only its pattern of words is read.
dialog = os.path.join(PLOVER_SRC, "plover", "gui_qt", "suggestions_dialog.py")
with open(dialog, encoding="utf-8") as f:
    SUGGESTIONS_WORD_RX = next(
        re.compile(ast.literal_eval(node.value.args[0]))
        for node in ast.walk(ast.parse(f.read()))
        if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", "") == "WORD_RX"
    )


class CaptureOutput:
    def __init__(self):
        self.instructions = []

    def send_backspaces(self, n):
        self.instructions.append(["b", n])

    def send_string(self, s):
        self.instructions.append(["s", s])

    def send_key_combination(self, c):
        self.instructions.append(["c", c])

    def send_engine_command(self, c):
        self.instructions.append(["e", c])


def answer(query):
    output = CaptureOutput()
    formatter = Formatter()
    formatter.set_output(output)
    for name, value in query.get("options", {}).items():
        setattr(formatter, name, value)
    translator = Translator()
    translator.set_min_undo_length(100)
    translator.add_listener(formatter.format)
    dictionary = StenoDictionary()
    for outline, text in query["entries"].items():
        dictionary[normalize_steno(outline)] = text
    translator.get_dictionary().set_dicts([dictionary])
    steps = []
    for steno in query["strokes"]:
        start = len(output.instructions)
        translator.translate(Stroke.from_steno(steno))
        translator.flush()
        if query.get("words"):
            retro = RetroFormatter(translator.get_state().translations)
            steps.append(retro.last_words(10, rx=SUGGESTIONS_WORD_RX))
        else:
            steps.append(output.instructions[start:])
    return steps


for line in sys.stdin:
    try:
        out = answer(json.loads(line))
    except Exception:
        out = "error"
    print(json.dumps(out), flush=True)
