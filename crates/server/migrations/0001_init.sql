-- Devices. Only the SHA-256 of each Bearer token is stored.
CREATE TABLE devices (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    platform    TEXT NOT NULL,
    token_hash  TEXT NOT NULL UNIQUE,
    created_at  INTEGER NOT NULL,
    last_seen   INTEGER NOT NULL DEFAULT 0,
    state_json  TEXT
);

-- Activity transitions. A row is open until the next row starts.
-- pub_* is what anonymous visitors saw, real_* what friends saw.
CREATE TABLE status_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    at          INTEGER NOT NULL,
    pub_kind    TEXT NOT NULL,
    pub_label   TEXT NOT NULL,
    pub_emoji   TEXT NOT NULL,
    pub_detail  TEXT,
    real_kind   TEXT NOT NULL,
    real_label  TEXT NOT NULL,
    real_emoji  TEXT NOT NULL,
    real_detail TEXT
);
CREATE INDEX status_log_at ON status_log(at);

-- Foreground app time per local day.
CREATE TABLE app_usage (
    day      TEXT NOT NULL,
    app      TEXT NOT NULL,
    category TEXT NOT NULL,
    seconds  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, app)
);

-- Small persistent key/value state (manual override, engine state, liveness).
CREATE TABLE kv (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);
