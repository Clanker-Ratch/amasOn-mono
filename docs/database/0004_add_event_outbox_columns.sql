-- =====================================================================
-- amasOn: use the event table as the outbox of NATS (#297, ADR 0009)
--
-- A service writes its event in the same transaction as the change, and later
-- publishes it to NATS and marks it. For that, dev_event gets:
--
--   - source: the service that publishes the event.
--   - published_at: when it was published, empty until then.
--   - An index to find the pending events of a service in order.
--
-- The events that already exist are marked as published when they happened,
-- with the source 'api': they are history and must not be sent.
--
-- The API does not write this table yet. From now on every insert must say
-- its source. It can run more than once: the second time it changes nothing,
-- and the pending events stay pending.
--
-- Rollback: it loses which events were published and by whom. Make a backup
-- first, stop the services that publish events, and:
--
--   ALTER TABLE dev_event
--     DROP INDEX dev_idx_event_outbox,
--     DROP COLUMN published_at,
--     DROP COLUMN source;
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_event
  ADD COLUMN IF NOT EXISTS source VARCHAR(40) NULL,
  ADD COLUMN IF NOT EXISTS published_at DATETIME(3) NULL,
  ADD INDEX IF NOT EXISTS dev_idx_event_outbox (source, published_at, id);

-- Only the events from before this script have no source.
UPDATE dev_event SET source = 'api', published_at = occurred_at
WHERE id > 0 AND source IS NULL;

ALTER TABLE dev_event MODIFY COLUMN source VARCHAR(40) NOT NULL;

-- Result: the first time, pending is 0.
SELECT source, COUNT(*) AS events, SUM(published_at IS NULL) AS pending
FROM dev_event GROUP BY source;
