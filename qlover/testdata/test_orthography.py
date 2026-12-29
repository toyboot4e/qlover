"""Reads the orthography of the test system as Plover has that of its systems, for the differential tests."""

import pathlib
import re
import tomllib

path = pathlib.Path(__file__).parent / "plugins" / "test" / "english" / "system.toml"
orthography = tomllib.loads(path.read_text(encoding="utf-8"))["orthography"]

RULES = [
    (re.compile(pattern, re.IGNORECASE), re.sub(r"\$\{(\d)\}", r"\\\1", replacement))
    for pattern, replacement in orthography["rules"]
]
ALIASES = orthography["aliases"]
WORD_LIST = orthography["word_list"]
