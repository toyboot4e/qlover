CREATE TABLE feedback (
  id INTEGER PRIMARY KEY,
  received_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  kind TEXT NOT NULL CHECK (kind IN ('bug', 'idea')),
  message TEXT NOT NULL,
  name TEXT NOT NULL,
  email TEXT,
  version TEXT,
  doctor TEXT
) STRICT;

CREATE INDEX feedback_received_at ON feedback (received_at);
