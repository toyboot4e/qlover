"""Answers queries with Plover's machines at serial ports, for the differential tests.

Each query is a JSON object with the `machine`, and `reads`, a list of bytes, with `null` for
silence. The answer is a JSON list of the keys of each stroke that the machine notifies.

The machine `stentura` takes other queries, as its loop waits for answers: `seq`, `block` and `byte`
of requests, a `response` to validate, and the `data` of a file. The answer is a JSON object of
the requests `open` and `read`, whether the response `is_valid`, and the `strokes` of the data.
"""

import json
import sys

import plover_stubs  # noqa: F401

# isort: split
from plover.machine import passport, procat, stentura, tx_bolt

MACHINES = {
    "tx-bolt": tx_bolt.TxBolt,
    "passport": passport.Passport,
    "procat": procat.ProCat,
}


class ScriptedPort:
    """Serial port that hands out the bytes of a query, and stops the machine after them."""

    def __init__(self, machine, reads):
        self.machine = machine
        self.reads = list(reads)

    def getSettingsDict(self):
        return {}

    def applySettingsDict(self, settings):
        pass

    def inWaiting(self):
        return self.reads.index(None) if None in self.reads else len(self.reads)

    def read(self, size):
        if not self.reads:
            self.machine.finished.set()
            return b""
        size = min(size, self.inWaiting())
        if size == 0:
            self.reads.pop(0)
            return b""
        read, self.reads = self.reads[:size], self.reads[size:]
        return bytes(read)


def strokes(query):
    machine = MACHINES[query["machine"]]({})
    machine.serial_port = ScriptedPort(machine, query["reads"])
    notified = []
    machine.add_stroke_callback(lambda keys: notified.append(sorted(keys)))
    machine.run()
    return notified


def stentura_answer(query):
    def packet(make, *args):
        return list(make(bytearray(1024), query["seq"], *args))

    return {
        "open": packet(stentura._make_open, b"A", b"REALTIME.000"),
        "read": packet(stentura._make_read, query["block"], query["byte"]),
        "is_valid": stentura._validate_response(bytes(query["response"])),
        "strokes": [sorted(keys) for keys in stentura._parse_strokes(bytes(query["data"]))],
    }


for line in sys.stdin:
    query = json.loads(line)
    answer = stentura_answer if query["machine"] == "stentura" else strokes
    print(json.dumps(answer(query)), flush=True)
