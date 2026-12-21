-- =====================================================================
-- amasOn: shipment number per pickup point (#534)
--
-- The course brief asks for a numbering of the services that is
-- independent at each delivery point (1, 2, 3... at every point). The
-- global id and tracking_code stay as they are; this adds the number of
-- the shipment inside its pickup point.
--
--   - dev_shipment.point_number: 1, 2, 3... per pickup point. NULL while
--     the shipment has no pickup point (home delivery, store orders).
--     (pickup_point_id, point_number) is unique.
--   - dev_pickup_point.last_shipment_number: the last number given at that
--     point. The API increments it in the same transaction that sets the
--     shipment's point, so two requests never get the same number.
--
-- Existing shipments with a pickup point are numbered by id order.
-- Both columns are nullable or have a default, so the old code keeps
-- working until the new one is released. It can run more than once.
--
-- Rollback, after a backup (it loses the numbers):
--   ALTER TABLE dev_shipment DROP INDEX uq_shipment_point_number,
--     DROP COLUMN point_number;
--   ALTER TABLE dev_pickup_point DROP COLUMN last_shipment_number;
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_pickup_point
  ADD COLUMN IF NOT EXISTS last_shipment_number INT NOT NULL DEFAULT 0;

ALTER TABLE dev_shipment
  ADD COLUMN IF NOT EXISTS point_number INT NULL;

-- Number what already exists, only the rows still without a number.
UPDATE dev_shipment s
JOIN (
  SELECT id, ROW_NUMBER() OVER (PARTITION BY pickup_point_id ORDER BY id) AS n
  FROM dev_shipment
  WHERE pickup_point_id IS NOT NULL
) numbered ON numbered.id = s.id
SET s.point_number = numbered.n
WHERE s.point_number IS NULL;

UPDATE dev_pickup_point p
SET p.last_shipment_number = COALESCE(
  (SELECT MAX(s.point_number) FROM dev_shipment s WHERE s.pickup_point_id = p.id), 0);

CREATE UNIQUE INDEX IF NOT EXISTS uq_shipment_point_number
  ON dev_shipment (pickup_point_id, point_number);

-- Result --------------------------------------------------------------
SELECT pickup_point_id, COUNT(*) AS shipments, MAX(point_number) AS last_number
FROM dev_shipment WHERE pickup_point_id IS NOT NULL
GROUP BY pickup_point_id ORDER BY pickup_point_id;
