"""Answers chord queries with the loop of Plover's Plover HID machine, for the differential tests.

Each query is a JSON object of the machine options `first_up_chord_send`, `double_tap_repeat`,
`repeat_delay_ms` and `repeat_interval_ms`, `reports`, a list of `[ms, keys]` with the time of each
key state in milliseconds and its keys as bits, and `end`, the time to stop at. The answer is a
JSON list of `[ms, keys, repeated]`, each chord the machine sends up to `end` with its time and
whether it is a repeat.

The loop runs on a fake clock in milliseconds, where waiting for a report takes no time.
"""

import json
import sys
import types
from queue import Empty

import plover_stubs  # noqa: F401

# isort: split
from plover.machine import plover_hid


class Clock:
    """Fake time of the loop, in milliseconds."""

    now = 0


plover_hid.time = types.SimpleNamespace(time=lambda: Clock.now / 1000)


class ScriptedQueue:
    """Report queue that hands out the reports of a query on the fake clock."""

    def __init__(self, machine, reports, end):
        self.machine = machine
        self.reports = list(reports)
        self.end = end
        self.last_was_report = False

    def get(self, timeout):
        timeout_ms = round(timeout * 1000)
        if self.reports and self.reports[0][0] <= Clock.now + timeout_ms:
            at, keys = self.reports.pop(0)
            Clock.now = max(Clock.now, at)
            self.last_was_report = True
            return bytes([0x50]) + keys.to_bytes(8, "big")
        Clock.now += timeout_ms
        self.last_was_report = False
        if not self.reports and Clock.now >= self.end:
            self.machine.finished.set()
        raise Empty


def answer(query):
    Clock.now = 0
    options = {
        "first_up_chord_send": query["first_up_chord_send"],
        "double_tap_repeat": query["double_tap_repeat"],
        "repeat_delay_ms": query["repeat_delay_ms"],
        "repeat_interval_ms": query["repeat_interval_ms"],
        "device_scan_interval_ms": 1000,
    }
    machine = plover_hid.PloverHid(options)
    queue = ScriptedQueue(machine, query["reports"], query["end"])
    machine._report_queue = queue
    sent = []
    machine._send = lambda keys: sent.append([Clock.now, keys, not queue.last_was_report])
    machine.run()
    # Plover's `_send` notifies nothing for a chord of no keys.
    return [chord for chord in sent if chord[1] and chord[0] <= query["end"]]


for line in sys.stdin:
    print(json.dumps(answer(json.loads(line))), flush=True)
