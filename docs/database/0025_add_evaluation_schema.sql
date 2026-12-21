-- =====================================================================
-- amasOn: bases, point and route codes, order points and access levels (#547)
--
-- Add the Sprint 4 evaluation schema before the API changes (#550, #553,
-- #554, #556). Existing rows get a deterministic code and vehicles use the
-- first active base (falling back to the first base). If there are vehicles
-- and no base, the database team must register the real base before running
-- this script. No fictional address is inserted.
--
-- The new columns remain nullable so the previous API can still insert rows.
-- New API code supplies the base and codes. Run with stop on error; rerunning
-- preserves already assigned bases and codes. Do not rerun after a later
-- migration extends these ENUMs. Afterward, the DBA reruns the API grants
-- script (amason_dev_app_privileges.sql) to expose the new read-only view.
--
-- Rollback: restore a backup from immediately before applying this migration.
-- It adds business data and audit values that must not be discarded piecemeal.
-- =====================================================================

-- USE your_database;

DELIMITER $$
BEGIN NOT ATOMIC
  IF EXISTS (SELECT 1 FROM dev_vehicle)
     AND NOT EXISTS (SELECT 1 FROM dev_warehouse) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Register a real warehouse before assigning existing vehicles to a base';
  END IF;
END$$
DELIMITER ;

ALTER TABLE dev_vehicle
  ADD COLUMN IF NOT EXISTS warehouse_id INT NULL,
  ADD CONSTRAINT dev_fk_vehicle_warehouse_id FOREIGN KEY IF NOT EXISTS (warehouse_id) REFERENCES dev_warehouse(id);

UPDATE dev_vehicle
SET warehouse_id = (SELECT id FROM dev_warehouse ORDER BY active DESC, id LIMIT 1)
WHERE warehouse_id IS NULL;

-- The same ENUM is used by both sides of the foreign key. Keep the existing
-- order to preserve numeric indices, and restore the original constraint.
ALTER TABLE dev_vehicle DROP FOREIGN KEY IF EXISTS dev_fk_vehicle_type;
ALTER TABLE dev_vehicle_type MODIFY COLUMN type
  ENUM('motorbike','van','truck','minivan') NOT NULL;
ALTER TABLE dev_vehicle MODIFY COLUMN type
  ENUM('motorbike','van','truck','minivan') NOT NULL;
INSERT INTO dev_vehicle_type (type, required_license) VALUES ('minivan','B')
ON DUPLICATE KEY UPDATE required_license = VALUES(required_license);
ALTER TABLE dev_vehicle
  ADD CONSTRAINT dev_fk_vehicle_type FOREIGN KEY IF NOT EXISTS (type) REFERENCES dev_vehicle_type(type);

ALTER TABLE dev_pickup_point ADD COLUMN IF NOT EXISTS code VARCHAR(32) NULL;
ALTER TABLE dev_route ADD COLUMN IF NOT EXISTS code VARCHAR(32) NULL;
UPDATE dev_pickup_point SET code = CONCAT('P-', id) WHERE code IS NULL;
UPDATE dev_route SET code = CONCAT('R-', id) WHERE code IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS dev_uq_pickup_point_code ON dev_pickup_point (code);
CREATE UNIQUE INDEX IF NOT EXISTS dev_uq_route_code ON dev_route (code);

ALTER TABLE dev_customer_order
  ADD COLUMN IF NOT EXISTS origin_pickup_point_id INT NULL,
  ADD COLUMN IF NOT EXISTS destination_pickup_point_id INT NULL,
  ADD CONSTRAINT dev_fk_order_origin_point FOREIGN KEY IF NOT EXISTS (origin_pickup_point_id) REFERENCES dev_pickup_point(id),
  ADD CONSTRAINT dev_fk_order_destination_point FOREIGN KEY IF NOT EXISTS (destination_pickup_point_id) REFERENCES dev_pickup_point(id),
  ADD CONSTRAINT IF NOT EXISTS dev_order_distinct_points
    CHECK (origin_pickup_point_id IS NULL OR destination_pickup_point_id IS NULL
           OR origin_pickup_point_id <> destination_pickup_point_id);

ALTER TABLE dev_folder_permission MODIFY COLUMN access_level
  ENUM('view','edit','owner') NOT NULL DEFAULT 'view';
ALTER TABLE dev_folder_grant MODIFY COLUMN access_level
  ENUM('view','edit','owner') NOT NULL DEFAULT 'view';
ALTER TABLE dev_document_permission MODIFY COLUMN access_level
  ENUM('view','edit','owner') NOT NULL DEFAULT 'view';
ALTER TABLE dev_document_grant MODIFY COLUMN access_level
  ENUM('view','edit','owner') NOT NULL DEFAULT 'view';
ALTER TABLE dev_audit_log MODIFY COLUMN action
  ENUM('create','update','delete','read','login','login_failed','download',
       'started','abandoned','failed','denied','logout') NOT NULL;

-- Count each order once, even when it contains several packages. The origin
-- count includes progressed orders, and the destination only received ones.
-- Legacy in_logistics also means a paid order, so it is not proof of pickup.
CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_pickup_point_counters AS
SELECT p.id AS pickup_point_id,
       (SELECT COUNT(*) FROM dev_shipment s WHERE s.pickup_point_id = p.id) AS shipments,
       (SELECT COUNT(*) FROM dev_customer_order o
        WHERE o.destination_pickup_point_id = p.id
          AND o.status IN ('delivered','received')) AS orders_delivered,
       (SELECT COUNT(*) FROM dev_customer_order o
        WHERE o.origin_pickup_point_id = p.id
          AND o.status IN ('shipped','out_for_delivery','delivered','received')) AS orders_picked_up
FROM dev_pickup_point p;

-- Keep existing view columns in their original order and append the new ones.
CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_vehicle AS
SELECT v.id, v.plate_number, v.type, v.model_id, v.max_load_kg, v.max_volume_m3,
       v.mileage, v.inspection_date, v.next_service_date, v.status, v.notes,
       v.row_version, m.make, m.model, t.required_license, v.warehouse_id
FROM dev_vehicle v JOIN dev_vehicle_type t ON t.type = v.type
LEFT JOIN dev_vehicle_model m ON m.id = v.model_id;

CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_route AS
SELECT r.id, r.assignment_id, r.status, r.deviation_threshold_m, r.route_geometry,
       r.confirmed_by, r.confirmed_at, r.started_at, r.finished_at, r.open_key,
       r.row_version, a.assignment_date AS route_date, a.vehicle_id, a.driver_id, r.code
FROM dev_route r JOIN dev_vehicle_assignment a ON a.id = r.assignment_id;

CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_customer_order AS
SELECT o.id, o.number, o.customer_id, o.order_date, o.channel, o.status, o.handled_by,
       o.notes, o.created_at, o.updated_at, o.row_version,
       CAST(COALESCE(t.base, 0) AS SIGNED) AS base_cents,
       CAST(COALESCE(t.tax, 0) AS SIGNED) AS tax_cents,
       CAST(COALESCE(t.base + t.tax, 0) AS SIGNED) AS total_cents,
       o.origin_pickup_point_id, o.destination_pickup_point_id
FROM dev_customer_order o
LEFT JOIN (
  SELECT l.order_id, SUM(l.base) AS base, SUM(l.tax) AS tax
  FROM (
    SELECT order_id, SUM(quantity * unit_price_cents) AS base,
           ROUND(SUM(quantity * unit_price_cents) * vat_rate / 100, 0) AS tax
    FROM dev_order_line GROUP BY order_id, vat_rate
  ) l GROUP BY l.order_id
) t ON t.order_id = o.id;
