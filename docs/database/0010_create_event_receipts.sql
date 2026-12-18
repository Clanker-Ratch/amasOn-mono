-- amasOn: persistent receipts for idempotent event handlers (#281).
-- This script can be run again. Apply it after the outbox columns (0004).
-- Rollback: stop JetStream consumers before dropping dev_event_receipt.
-- Dropping the table loses the information used to recognise redeliveries.

CREATE TABLE IF NOT EXISTS dev_event_receipt (
  consumer VARCHAR(80) NOT NULL,
  event_id BIGINT UNSIGNED NOT NULL,
  PRIMARY KEY (consumer, event_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
