CREATE TABLE runs (
    id           INTEGER PRIMARY KEY,
    command      TEXT NOT NULL CHECK (command IN ('run', 'download', 'send')),
    account      TEXT,
    unattended   INTEGER NOT NULL CHECK (unattended IN (0, 1)),
    started_at   TEXT NOT NULL,
    finished_at  TEXT,
    outcome      TEXT NOT NULL CHECK (outcome IN
                     ('running', 'success', 'problems', 'interrupted', 'failed')),
    details      TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(details)),
    CHECK (outcome IN ('running', 'interrupted') OR finished_at IS NOT NULL)
);
