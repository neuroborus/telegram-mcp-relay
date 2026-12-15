-- Historical routes and replies have no delegation provenance.
ALTER TABLE message_routes ADD COLUMN delegation_generation INTEGER
    CHECK(delegation_generation BETWEEN 1 AND 9007199254740991);

ALTER TABLE replies ADD COLUMN delegation_sender_user_id INTEGER
    CHECK(delegation_sender_user_id BETWEEN 1 AND 4503599627370495);
ALTER TABLE replies ADD COLUMN delegation_generation INTEGER CHECK(
    (delegation_generation IS NULL AND delegation_sender_user_id IS NULL)
    OR (delegation_generation IS NOT NULL AND delegation_generation BETWEEN 1 AND 9007199254740991
        AND delegation_sender_user_id IS NOT NULL
        AND text_or_caption IS NOT NULL AND attachment_metadata_json IS NULL)
);
