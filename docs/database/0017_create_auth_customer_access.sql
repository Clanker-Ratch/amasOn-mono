-- #283: Auth-owned projection of customer and collaborator session access.
-- Apply before starting the split auth process. Safe to run again.
-- Rollback: switch Caddy back to the monolith before dropping this table.

CREATE TABLE IF NOT EXISTS dev_auth_customer_access (
  user_id INT NOT NULL PRIMARY KEY,
  customer_active BOOLEAN NOT NULL DEFAULT FALSE,
  driver BOOLEAN NOT NULL DEFAULT FALSE,
  pickup_point BOOLEAN NOT NULL DEFAULT FALSE,
  seller BOOLEAN NOT NULL DEFAULT FALSE,
  event_id BIGINT UNSIGNED NOT NULL DEFAULT 0
);
