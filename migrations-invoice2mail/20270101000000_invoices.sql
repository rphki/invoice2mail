CREATE TABLE invoices (
    id              INTEGER PRIMARY KEY,
    account         TEXT NOT NULL,
    provider        TEXT NOT NULL CHECK (provider IN ('o2', 'vodafone')),
    external_id     TEXT NOT NULL,
    number          TEXT NOT NULL,
    issued_on       TEXT NOT NULL,
    relative_path   TEXT NOT NULL UNIQUE,
    sha256          TEXT NOT NULL CHECK (length(sha256) = 64),
    archived_at     TEXT NOT NULL,
    recipient       TEXT,
    mail_status     TEXT NOT NULL CHECK (mail_status IN
                        ('disabled', 'pending', 'sending', 'uncertain', 'sent')),
    attempts        INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_attempt_at TEXT,
    sent_at         TEXT,
    last_error      TEXT,
    UNIQUE (account, provider, external_id),
    CHECK ((mail_status = 'disabled') = (recipient IS NULL)),
    CHECK (mail_status <> 'sent' OR sent_at IS NOT NULL)
);

CREATE INDEX invoices_outbox ON invoices (mail_status, issued_on, id);
