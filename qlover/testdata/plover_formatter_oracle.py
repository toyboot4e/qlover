"""Answers translation queries with Plover's translator and formatter, for the differential tests.

Run it with the Python of `PLOVER_STROKE_PYTHON` and the Plover sources in `PLOVER_SRC`. Each
query is a JSON object of `entries`, a Plover JSON dictionary, and `strokes`, in steno notation.
The answer is a JSON list with the output of each stroke, `[["b", 3], ["s", "text"], ["c", "combo"],
["e", "command"]]`, or `"error"` if Plover raises.

The English system runs without its orthography word list, which qlover does not ship, and undo
with no history does nothing, as in qlover.
"""

import configparser
import importlib
import importlib.abc
import importlib.machinery
import json
import os
import sys
import types

PLOVER_SRC = os.environ["PLOVER_SRC"]
sys.path.insert(0, PLOVER_SRC)


class _Dummy:
    """Stands in for any value of a module that Plover imports but formatting never uses."""

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        return _Dummy()

    def __call__(self, *args, **kwargs):
        return _Dummy()

    def __iter__(self):
        return iter(())

    def __bool__(self):
        return False

    def __getitem__(self, key):
        return _Dummy()

    def __str__(self):
        return ""

    def __fspath__(self):
        return "/nonexistent"


class _DummyModule(types.ModuleType):
    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        return _Dummy()


class _DummyFinder(importlib.abc.MetaPathFinder, importlib.abc.Loader):
    """Imports a dummy for any missing module outside Plover, such as GUI and OS libraries."""

    def find_spec(self, fullname, path, target=None):
        if fullname.split(".")[0] == "plover":
            return None
        return importlib.machinery.ModuleSpec(fullname, self)

    def create_module(self, spec):
        return _DummyModule(spec.name)

    def exec_module(self, module):
        pass


sys.meta_path.append(_DummyFinder())

from plover import system  # noqa: E402
from plover.formatting import Formatter  # noqa: E402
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
system.ORTHOGRAPHY_WORDS = {}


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
        steps.append(output.instructions[start:])
    return steps


for line in sys.stdin:
    try:
        out = answer(json.loads(line))
    except Exception:
        out = "error"
    print(json.dumps(out), flush=True)
