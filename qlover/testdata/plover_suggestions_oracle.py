"""Answers queries with Plover's lookups and suggestions, for the differential tests.

Each query is a JSON object of `dicts`, Plover JSON dictionaries with the first taking precedence,
`enabled`, whether each dictionary is enabled, `text` and `outlines`. The answer is a JSON object of `suggestions`, a list of
`[text, [outline, ...]]` in Plover's order, and `lookups`, the translation of each outline or null.
"""

import json
import sys

import plover_stubs  # noqa: F401

# isort: split
from plover.steno_dictionary import StenoDictionary, StenoDictionaryCollection
from plover.suggestions import Suggestions


def answer(query):
    dicts = []
    for entries, enabled in zip(query["dicts"], query["enabled"]):
        d = StenoDictionary()
        d.update((tuple(k.split("/")), v) for k, v in entries.items())
        d.enabled = enabled
        dicts.append(d)
    collection = StenoDictionaryCollection(dicts)
    suggestions = Suggestions(collection).find(query["text"])
    return {
        "suggestions": [[s.text, ["/".join(o) for o in s.steno_list]] for s in suggestions],
        "lookups": [collection.lookup(tuple(o.split("/"))) for o in query["outlines"]],
    }


for line in sys.stdin:
    print(json.dumps(answer(json.loads(line))), flush=True)
