-- The durable singleton holds the counter independently of Telegram cursor updates.
ALTER TABLE telegram_cursor ADD COLUMN delegation_generation INTEGER NOT NULL DEFAULT 0
    CHECK(delegation_generation BETWEEN 0 AND 9007199254740991);
