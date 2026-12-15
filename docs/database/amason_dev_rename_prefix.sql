-- =====================================================================
-- amasOn: move the development database from DEV_ to dev_
--
-- Renames every DEV_ table of the selected database to dev_, and replaces
-- the old views and triggers with new ones that read the dev_ tables. It
-- keeps the data, the indexes and the foreign keys.
--
-- Run it ONCE, on the normalised database: the one with the DEV_v_ views.
-- The API looks for the prefix of DB_TABLE_PREFIX, so it cannot log anybody
-- in between this script and the release that uses dev_: run both together.
--
-- MAKE A BACKUP FIRST: MariaDB cannot roll back these changes. Run it with
-- "stop on error" on, the default in Workbench and in the command line
-- client.
--
-- Section 1 checks the database before anything is changed. If it fails, the
-- name of the constraint in the error says why, for example
-- "rename_precheck_nothing_to_rename". That one also means that the script
-- has already run, or that the server ignores upper and lower case
-- (lower_case_table_names = 1) and does not need it.
--
-- It needs permission to create views and triggers. Creating the triggers
-- comes after the rest: if the server does not allow it (error 1419), ask its
-- administrator to run from section 5 to the end.
-- =====================================================================

-- USE your_database;

-- =====================================================================
-- 1. Check the database. Nothing is changed in this section.
-- =====================================================================

DROP TEMPORARY TABLE IF EXISTS rename_precheck;
CREATE TEMPORARY TABLE rename_precheck (
  tables_to_rename INT NOT NULL,
  names_taken INT NOT NULL,
  known_views INT NOT NULL,
  other_views INT NOT NULL,
  other_triggers INT NOT NULL,
  other_routines INT NOT NULL,
  CONSTRAINT rename_precheck_nothing_to_rename CHECK (tables_to_rename > 0),
  CONSTRAINT rename_precheck_dev_name_already_taken CHECK (names_taken = 0),
  CONSTRAINT rename_precheck_database_is_not_normalised CHECK (known_views = 10),
  CONSTRAINT rename_precheck_unknown_view_uses_old_names CHECK (other_views = 0),
  CONSTRAINT rename_precheck_unknown_trigger_uses_old_names CHECK (other_triggers = 0),
  CONSTRAINT rename_precheck_unknown_routine_uses_old_names CHECK (other_routines = 0)
);

-- BINARY makes the comparison tell DEV_ from dev_.
INSERT INTO rename_precheck SELECT
  (SELECT COUNT(*) FROM information_schema.TABLES
    WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE' AND BINARY LEFT(TABLE_NAME, 4) = 'DEV_'),
  (SELECT COUNT(*) FROM information_schema.TABLES o
    JOIN information_schema.TABLES n ON n.TABLE_SCHEMA = o.TABLE_SCHEMA
      AND BINARY n.TABLE_NAME = BINARY CONCAT('dev_', SUBSTRING(o.TABLE_NAME, 5))
    WHERE o.TABLE_SCHEMA = DATABASE() AND BINARY LEFT(o.TABLE_NAME, 4) = 'DEV_'),
  (SELECT COUNT(*) FROM information_schema.VIEWS
    WHERE TABLE_SCHEMA = DATABASE() AND BINARY TABLE_NAME IN (
      'DEV_v_customer', 'DEV_v_vehicle', 'DEV_v_customer_order',
      'DEV_v_invoice', 'DEV_v_message', 'DEV_v_route',
      'DEV_v_shipment', 'DEV_v_vehicle_incident', 'DEV_v_vehicle_position',
      'DEV_v_vehicle_maintenance')),
  (SELECT COUNT(*) FROM information_schema.VIEWS
    WHERE TABLE_SCHEMA = DATABASE()
    AND (BINARY LEFT(TABLE_NAME, 4) = 'DEV_' OR LOCATE(BINARY 'DEV_', VIEW_DEFINITION) > 0)
    AND BINARY TABLE_NAME NOT IN (
      'DEV_v_customer', 'DEV_v_vehicle', 'DEV_v_customer_order',
      'DEV_v_invoice', 'DEV_v_message', 'DEV_v_route',
      'DEV_v_shipment', 'DEV_v_vehicle_incident', 'DEV_v_vehicle_position',
      'DEV_v_vehicle_maintenance')),
  (SELECT COUNT(*) FROM information_schema.TRIGGERS
    WHERE TRIGGER_SCHEMA = DATABASE()
    AND (BINARY LEFT(EVENT_OBJECT_TABLE, 4) = 'DEV_' OR LOCATE(BINARY 'DEV_', ACTION_STATEMENT) > 0)
    AND TRIGGER_NAME NOT IN (
      'dev_trg_shipment_sector_insert', 'dev_trg_shipment_sector_update', 'dev_trg_delivery_note_customer_insert',
      'dev_trg_delivery_note_customer_update', 'dev_trg_invoice_customer_update', 'dev_trg_customer_order_customer_update')),
  (SELECT COUNT(*) FROM information_schema.ROUTINES
    WHERE ROUTINE_SCHEMA = DATABASE() AND LOCATE(BINARY 'DEV_', ROUTINE_DEFINITION) > 0)
  + (SELECT COUNT(*) FROM information_schema.EVENTS
    WHERE EVENT_SCHEMA = DATABASE() AND LOCATE(BINARY 'DEV_', EVENT_DEFINITION) > 0);

DROP TEMPORARY TABLE rename_precheck;

-- Remember the columns of the old views, to check in section 6 that the new
-- ones still have them all.
DROP TEMPORARY TABLE IF EXISTS rename_old_view_columns;
CREATE TEMPORARY TABLE rename_old_view_columns AS
SELECT CONCAT('dev_', SUBSTRING(c.TABLE_NAME, 5)) AS view_name, c.COLUMN_NAME AS column_name
FROM information_schema.COLUMNS c
WHERE c.TABLE_SCHEMA = DATABASE() AND BINARY LEFT(c.TABLE_NAME, 6) = 'DEV_v_'
  AND c.TABLE_NAME IN (SELECT v.TABLE_NAME FROM information_schema.VIEWS v WHERE v.TABLE_SCHEMA = DATABASE());

-- =====================================================================
-- 2. Drop the old triggers and views: the old table names are inside them
-- =====================================================================

DROP TRIGGER IF EXISTS dev_trg_shipment_sector_insert;
DROP TRIGGER IF EXISTS dev_trg_shipment_sector_update;
DROP TRIGGER IF EXISTS dev_trg_delivery_note_customer_insert;
DROP TRIGGER IF EXISTS dev_trg_delivery_note_customer_update;
DROP TRIGGER IF EXISTS dev_trg_invoice_customer_update;
DROP TRIGGER IF EXISTS dev_trg_customer_order_customer_update;

DROP VIEW IF EXISTS DEV_v_customer;
DROP VIEW IF EXISTS DEV_v_vehicle;
DROP VIEW IF EXISTS DEV_v_customer_order;
DROP VIEW IF EXISTS DEV_v_invoice;
DROP VIEW IF EXISTS DEV_v_message;
DROP VIEW IF EXISTS DEV_v_route;
DROP VIEW IF EXISTS DEV_v_shipment;
DROP VIEW IF EXISTS DEV_v_vehicle_incident;
DROP VIEW IF EXISTS DEV_v_vehicle_position;
DROP VIEW IF EXISTS DEV_v_vehicle_maintenance;

-- =====================================================================
-- 3. Rename every table in one statement: if one fails, none changes
-- =====================================================================

SET @old_group_concat_max_len = @@SESSION.group_concat_max_len;
SET SESSION group_concat_max_len = 1000000;

SELECT CONCAT('RENAME TABLE ', GROUP_CONCAT(
         CONCAT('`', TABLE_NAME, '` TO `dev_', SUBSTRING(TABLE_NAME, 5), '`') ORDER BY TABLE_NAME SEPARATOR ', '))
INTO @rename_tables
FROM information_schema.TABLES
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE' AND BINARY LEFT(TABLE_NAME, 4) = 'DEV_';

PREPARE rename_tables FROM @rename_tables;
EXECUTE rename_tables;
DEALLOCATE PREPARE rename_tables;

SET SESSION group_concat_max_len = @old_group_concat_max_len;

-- =====================================================================
-- 4. Create the new views. Same definitions as the old ones.
-- =====================================================================

CREATE SQL SECURITY INVOKER VIEW dev_v_customer AS
SELECT c.*, p.name AS province
FROM dev_customer c LEFT JOIN dev_province p ON p.code = LEFT(c.postal_code, 2);

CREATE SQL SECURITY INVOKER VIEW dev_v_vehicle AS
SELECT v.*, m.make, m.model, t.required_license
FROM dev_vehicle v
JOIN dev_vehicle_type t ON t.type = v.type
LEFT JOIN dev_vehicle_model m ON m.id = v.model_id;

-- VAT is rounded once for each rate.
CREATE SQL SECURITY INVOKER VIEW dev_v_customer_order AS
SELECT o.*,
       CAST(COALESCE(t.base, 0) AS SIGNED) AS base_cents,
       CAST(COALESCE(t.tax, 0) AS SIGNED) AS tax_cents,
       CAST(COALESCE(t.base + t.tax, 0) AS SIGNED) AS total_cents
FROM dev_customer_order o
LEFT JOIN (
  SELECT l.order_id, SUM(l.base) AS base, SUM(l.tax) AS tax
  FROM (SELECT order_id, SUM(quantity * unit_price_cents) AS base,
               ROUND(SUM(quantity * unit_price_cents) * vat_rate / 100) AS tax
        FROM dev_order_line GROUP BY order_id, vat_rate) l
  GROUP BY l.order_id) t ON t.order_id = o.id;

CREATE SQL SECURITY INVOKER VIEW dev_v_invoice AS
SELECT i.*,
       CASE
         WHEN i.voided = 1 THEN 'voided'
         WHEN (SELECT COALESCE(SUM(p.amount_cents), 0) FROM dev_payment p
               WHERE p.invoice_id = i.id AND p.status = 'collected') >= i.total_cents THEN 'paid'
         WHEN i.due_date < CURDATE() THEN 'overdue'
         ELSE 'pending'
       END AS status
FROM dev_invoice i;

CREATE SQL SECURITY INVOKER VIEW dev_v_message AS
SELECT m.*,
       IF(m.sender_contact_id IS NOT NULL OR EXISTS (SELECT 1 FROM dev_message_recipient r
            WHERE r.message_id = m.id AND r.contact_id IS NOT NULL), 'external', 'internal') AS type
FROM dev_message m;

CREATE SQL SECURITY INVOKER VIEW dev_v_route AS
SELECT r.*, a.assignment_date AS route_date, a.vehicle_id, a.driver_id
FROM dev_route r JOIN dev_vehicle_assignment a ON a.id = r.assignment_id;

CREATE SQL SECURITY INVOKER VIEW dev_v_shipment AS
SELECT s.*, h.status, h.sequence AS status_sequence, h.changed_at AS status_changed_at,
       (SELECT t.estimated_time FROM dev_route_stop t
        WHERE t.shipment_id = s.id AND t.status <> 'reassigned' ORDER BY t.id DESC LIMIT 1) AS estimated_time
FROM dev_shipment s
LEFT JOIN dev_shipment_status_history h ON h.shipment_id = s.id
  AND h.sequence = (SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id = s.id);

CREATE SQL SECURITY INVOKER VIEW dev_v_vehicle_incident AS
SELECT i.id, COALESCE(i.vehicle_id, a.vehicle_id) AS vehicle_id,
       COALESCE(i.driver_id, a.driver_id) AS driver_id, i.route_id,
       i.type, i.source, i.description, i.latitude, i.longitude, i.status,
       i.rescue_route_id, ra.vehicle_id AS rescue_vehicle_id,
       i.reported_at, i.resolved_at, i.row_version
FROM dev_vehicle_incident i
LEFT JOIN dev_route r ON r.id = i.route_id
LEFT JOIN dev_vehicle_assignment a ON a.id = r.assignment_id
LEFT JOIN dev_route rr ON rr.id = i.rescue_route_id
LEFT JOIN dev_vehicle_assignment ra ON ra.id = rr.assignment_id;

CREATE SQL SECURITY INVOKER VIEW dev_v_vehicle_position AS
SELECT p.id, COALESCE(p.vehicle_id, a.vehicle_id) AS vehicle_id, p.route_id,
       p.latitude, p.longitude, p.speed_kmh, p.simulated, p.recorded_at
FROM dev_vehicle_position p
LEFT JOIN dev_route r ON r.id = p.route_id
LEFT JOIN dev_vehicle_assignment a ON a.id = r.assignment_id;

CREATE SQL SECURITY INVOKER VIEW dev_v_vehicle_maintenance AS
SELECT m.id, COALESCE(m.vehicle_id, i.vehicle_id, a.vehicle_id) AS vehicle_id,
       m.type, m.incident_id, m.description, m.workshop, m.start_date,
       m.expected_end_date, m.end_date, m.mileage, m.cost_cents, m.document_id,
       m.status, m.recorded_by, m.created_at, m.row_version
FROM dev_vehicle_maintenance m
LEFT JOIN dev_vehicle_incident i ON i.id = m.incident_id
LEFT JOIN dev_route r ON r.id = i.route_id
LEFT JOIN dev_vehicle_assignment a ON a.id = r.assignment_id;

-- =====================================================================
-- 5. Create the new triggers. Same definitions as the old ones.
-- =====================================================================

DELIMITER $$

-- A sector never holds more parcels than its capacity. Locking the sector row
-- makes the second person wait and count again. Parcels that have left the
-- warehouse do not count.
CREATE TRIGGER dev_trg_shipment_sector_insert BEFORE INSERT ON dev_shipment FOR EACH ROW
BEGIN
  DECLARE v_capacity INT;
  DECLARE v_used INT;
  IF NEW.sector_id IS NOT NULL THEN
    SELECT capacity INTO v_capacity FROM dev_warehouse_sector WHERE id = NEW.sector_id FOR UPDATE;
    SELECT COUNT(*) INTO v_used FROM dev_shipment s
      WHERE s.sector_id = NEW.sector_id AND NOT EXISTS (
        SELECT 1 FROM dev_shipment_status_history h WHERE h.shipment_id = s.id
          AND h.status IN ('out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled')
          AND h.sequence = (SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id = s.id))
      LOCK IN SHARE MODE;
    IF v_used >= v_capacity THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The warehouse sector is full';
    END IF;
  END IF;
END$$

CREATE TRIGGER dev_trg_shipment_sector_update BEFORE UPDATE ON dev_shipment FOR EACH ROW
BEGIN
  DECLARE v_capacity INT;
  DECLARE v_used INT;
  IF NEW.sector_id IS NOT NULL AND NOT (NEW.sector_id <=> OLD.sector_id) THEN
    SELECT capacity INTO v_capacity FROM dev_warehouse_sector WHERE id = NEW.sector_id FOR UPDATE;
    SELECT COUNT(*) INTO v_used FROM dev_shipment s
      WHERE s.sector_id = NEW.sector_id AND NOT EXISTS (
        SELECT 1 FROM dev_shipment_status_history h WHERE h.shipment_id = s.id
          AND h.status IN ('out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled')
          AND h.sequence = (SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id = s.id))
      LOCK IN SHARE MODE;
    IF v_used >= v_capacity THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The warehouse sector is full';
    END IF;
  END IF;
END$$

-- An invoice only groups delivery notes of its own customer.
CREATE TRIGGER dev_trg_delivery_note_customer_insert BEFORE INSERT ON dev_delivery_note FOR EACH ROW
BEGIN
  IF NEW.invoice_id IS NOT NULL
     AND (SELECT customer_id FROM dev_invoice WHERE id = NEW.invoice_id)
      <> (SELECT customer_id FROM dev_customer_order WHERE id = NEW.order_id) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice and the order belong to different customers';
  END IF;
END$$

CREATE TRIGGER dev_trg_delivery_note_customer_update BEFORE UPDATE ON dev_delivery_note FOR EACH ROW
BEGIN
  IF NEW.invoice_id IS NOT NULL
     AND (SELECT customer_id FROM dev_invoice WHERE id = NEW.invoice_id)
      <> (SELECT customer_id FROM dev_customer_order WHERE id = NEW.order_id) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice and the order belong to different customers';
  END IF;
END$$

-- ...and that customer cannot be changed afterwards on either side.
CREATE TRIGGER dev_trg_invoice_customer_update BEFORE UPDATE ON dev_invoice FOR EACH ROW
BEGIN
  IF NEW.customer_id <> OLD.customer_id
     AND EXISTS (SELECT 1 FROM dev_delivery_note WHERE invoice_id = OLD.id) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The customer of an invoice with delivery notes cannot change';
  END IF;
END$$

CREATE TRIGGER dev_trg_customer_order_customer_update BEFORE UPDATE ON dev_customer_order FOR EACH ROW
BEGIN
  IF NEW.customer_id <> OLD.customer_id
     AND EXISTS (SELECT 1 FROM dev_delivery_note WHERE order_id = OLD.id) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The customer of an order with a delivery note cannot change';
  END IF;
END$$

DELIMITER ;

-- =====================================================================
-- 6. Check the result
-- =====================================================================

DROP TEMPORARY TABLE IF EXISTS rename_postcheck;
CREATE TEMPORARY TABLE rename_postcheck (
  old_names INT NOT NULL,
  new_views INT NOT NULL,
  new_triggers INT NOT NULL,
  lost_columns INT NOT NULL,
  CONSTRAINT rename_postcheck_old_names_left CHECK (old_names = 0),
  CONSTRAINT rename_postcheck_view_missing CHECK (new_views = 10),
  CONSTRAINT rename_postcheck_trigger_missing CHECK (new_triggers = 6),
  CONSTRAINT rename_postcheck_view_lost_a_column CHECK (lost_columns = 0)
);

INSERT INTO rename_postcheck SELECT
  (SELECT COUNT(*) FROM information_schema.TABLES
    WHERE TABLE_SCHEMA = DATABASE() AND BINARY LEFT(TABLE_NAME, 4) = 'DEV_')
  + (SELECT COUNT(*) FROM information_schema.VIEWS
    WHERE TABLE_SCHEMA = DATABASE() AND LOCATE(BINARY 'DEV_', VIEW_DEFINITION) > 0)
  + (SELECT COUNT(*) FROM information_schema.TRIGGERS
    WHERE TRIGGER_SCHEMA = DATABASE() AND LOCATE(BINARY 'DEV_', ACTION_STATEMENT) > 0)
  + (SELECT COUNT(*) FROM information_schema.REFERENTIAL_CONSTRAINTS
    WHERE CONSTRAINT_SCHEMA = DATABASE() AND BINARY LEFT(REFERENCED_TABLE_NAME, 4) = 'DEV_'),
  (SELECT COUNT(*) FROM information_schema.VIEWS
    WHERE TABLE_SCHEMA = DATABASE() AND BINARY TABLE_NAME IN (
      'dev_v_customer', 'dev_v_vehicle', 'dev_v_customer_order',
      'dev_v_invoice', 'dev_v_message', 'dev_v_route',
      'dev_v_shipment', 'dev_v_vehicle_incident', 'dev_v_vehicle_position',
      'dev_v_vehicle_maintenance')),
  (SELECT COUNT(*) FROM information_schema.TRIGGERS
    WHERE TRIGGER_SCHEMA = DATABASE() AND TRIGGER_NAME IN (
      'dev_trg_shipment_sector_insert', 'dev_trg_shipment_sector_update', 'dev_trg_delivery_note_customer_insert',
      'dev_trg_delivery_note_customer_update', 'dev_trg_invoice_customer_update', 'dev_trg_customer_order_customer_update')),
  (SELECT COUNT(*) FROM rename_old_view_columns o
    WHERE NOT EXISTS (SELECT 1 FROM information_schema.COLUMNS c
      WHERE c.TABLE_SCHEMA = DATABASE() AND BINARY c.TABLE_NAME = BINARY o.view_name
        AND c.COLUMN_NAME = o.column_name));

DROP TEMPORARY TABLE rename_postcheck;
DROP TEMPORARY TABLE rename_old_view_columns;

-- Every view must answer. An invalid one stops the script here.
SELECT 'dev_v_customer' AS checked_view, COUNT(*) AS row_count FROM dev_v_customer
UNION ALL SELECT 'dev_v_vehicle', COUNT(*) FROM dev_v_vehicle
UNION ALL SELECT 'dev_v_customer_order', COUNT(*) FROM dev_v_customer_order
UNION ALL SELECT 'dev_v_invoice', COUNT(*) FROM dev_v_invoice
UNION ALL SELECT 'dev_v_message', COUNT(*) FROM dev_v_message
UNION ALL SELECT 'dev_v_route', COUNT(*) FROM dev_v_route
UNION ALL SELECT 'dev_v_shipment', COUNT(*) FROM dev_v_shipment
UNION ALL SELECT 'dev_v_vehicle_incident', COUNT(*) FROM dev_v_vehicle_incident
UNION ALL SELECT 'dev_v_vehicle_position', COUNT(*) FROM dev_v_vehicle_position
UNION ALL SELECT 'dev_v_vehicle_maintenance', COUNT(*) FROM dev_v_vehicle_maintenance;

-- =====================================================================
-- 7. Permissions given table by table
-- =====================================================================
-- MariaDB leaves them on the old names. If this returns rows, the server
-- administrator must run each grant_to_run. An empty result means that
-- permissions were given on the whole database and nothing is missing. Only
-- an administrator sees the permissions of other users.

SELECT CONCAT('GRANT ', GROUP_CONCAT(PRIVILEGE_TYPE ORDER BY PRIVILEGE_TYPE SEPARATOR ', '),
              ' ON `', TABLE_SCHEMA, '`.`dev_', SUBSTRING(TABLE_NAME, 5), '` TO ', GRANTEE,
              IF(MAX(IS_GRANTABLE = 'YES'), ' WITH GRANT OPTION', ''), ';') AS grant_to_run
FROM information_schema.TABLE_PRIVILEGES
WHERE TABLE_SCHEMA = DATABASE() AND BINARY LEFT(TABLE_NAME, 4) = 'DEV_'
GROUP BY GRANTEE, TABLE_SCHEMA, TABLE_NAME
UNION ALL
SELECT CONCAT('GRANT ', PRIVILEGE_TYPE, ' (', GROUP_CONCAT(CONCAT('`', COLUMN_NAME, '`') SEPARATOR ', '),
              ') ON `', TABLE_SCHEMA, '`.`dev_', SUBSTRING(TABLE_NAME, 5), '` TO ', GRANTEE, ';')
FROM information_schema.COLUMN_PRIVILEGES
WHERE TABLE_SCHEMA = DATABASE() AND BINARY LEFT(TABLE_NAME, 4) = 'DEV_'
GROUP BY GRANTEE, TABLE_SCHEMA, TABLE_NAME, PRIVILEGE_TYPE;
