-- =====================================================================
-- amasOn: capacity and opening hours of a pickup point application (#429)
--
-- A shop applies to be a pickup point with its tax ID, name, address, opening
-- hours and capacity (docs/specification.md, "Marketplace and
-- collaborators"). The collaborator gives the first ones; the capacity and the
-- opening hours had nowhere to go until the point exists. This script adds:
--
--   - dev_logistics_application.capacity, in parcels, only for the service
--     pickup_point.
--   - dev_logistics_application_hours, with the same shape as
--     dev_pickup_point_hours, so approving the application can copy the rows
--     to the new point.
--
-- A check cannot read another table, so the database does not stop hours on
-- a driver application: the API only writes them for pickup_point.
--
-- It can run more than once (IF NOT EXISTS).
--
-- Rollback, after a backup (it loses the data):
--   DROP TABLE dev_logistics_application_hours;
--   ALTER TABLE dev_logistics_application
--     DROP CONSTRAINT dev_logistics_application_chk3, DROP COLUMN capacity;
-- =====================================================================

ALTER TABLE dev_logistics_application
  ADD COLUMN IF NOT EXISTS capacity INT NULL AFTER reason,
  ADD CONSTRAINT IF NOT EXISTS dev_logistics_application_chk3
    CHECK (capacity IS NULL OR service = 'pickup_point' AND capacity > 0);

CREATE TABLE IF NOT EXISTS dev_logistics_application_hours (
  application_id INT NOT NULL,
  weekday TINYINT NOT NULL,
  opens_at TIME NOT NULL,
  closes_at TIME NOT NULL,
  PRIMARY KEY (application_id, weekday, opens_at),
  CONSTRAINT dev_fk_logistics_application_hours_application_id FOREIGN KEY (application_id)
    REFERENCES dev_logistics_application (id) ON DELETE CASCADE,
  CONSTRAINT dev_logistics_application_hours_chk1 CHECK (weekday BETWEEN 1 AND 7),
  CONSTRAINT dev_logistics_application_hours_chk2 CHECK (closes_at > opens_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
