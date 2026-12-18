-- COM-06 (#200): retain the IMAP origin and authentication verdict.
-- Safe to apply more than once. Existing messages remain unchanged.
-- Rollback: revert the API first, then drop inbound_origin. This loses the verdicts.
ALTER TABLE dev_message
    ADD COLUMN IF NOT EXISTS inbound_origin
    ENUM('verified', 'unverified', 'unverified_identity') NULL;
