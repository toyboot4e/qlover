"""Answers lookup queries with Plover's suggestions, for the differential tests.

Each query is a JSON object of `dicts`, Plover JSON dictionaries with the first taking precedence,
and `text`. The answer is a JSON list of `[text, [outline, ...]]`, in Plover's order.
"""

import json
import sys

import plover_stubs  # noqa: F401

# isort: split
from plover.steno_dictionary import StenoDictionary, StenoDictionaryCollection
from plover.suggestions import Suggestions


def answer(query):
    dicts = []
    for entries in query["dicts"]:
        d = StenoDictionary()
        d.update((tuple(k.split("/")), v) for k, v in entries.items())
        dicts.append(d)
    suggestions = Suggestions(StenoDictionaryCollection(dicts)).find(query["text"])
    return [[s.text, ["/".join(o) for o in s.steno_list]] for s in suggestions]


for line in sys.stdin:
    print(json.dumps(answer(json.loads(line))), flush=True)
