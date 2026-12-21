-- =====================================================================
-- amasOn: one database account per service (#287, ADR 0009 step 6)
--
-- Until December 18 this script was 0008 (PR #352). Issue #287 was
-- misunderstood: it asked for a test account of the web for each area, so
-- 0008 now loads those accounts, and this script moved here. Only this note is
-- new: the grants are the same, so if it already ran as 0008, running it again
-- changes nothing.
--
-- Each service of ADR 0009 connects with its own account, with privileges
-- only on the tables it owns (annex "Table ownership" of the ADR):
--
--   - owner:  SELECT, INSERT, UPDATE and DELETE on the tables of the service.
--   - append: SELECT and INSERT. Only dev_audit_log, which nobody may change
--             (docs/specification.md, "Security, permissions and audit").
--   - outbox: SELECT, INSERT and UPDATE on dev_event, the outbox every service
--             shares. Its relay marks its own rows as published.
--   - read:   SELECT. The reference tables dev_province, dev_rate and
--             dev_setting for every service, and the views of a service.
--
-- The list below (service_grant) is the single record of who may use which
-- table. The CI job "Table ownership" reads it too and fails a PR whose service
-- uses a table it has no grant for. Change both through this kind of script.
--
-- Not granted to anyone:
--   - dev_v_invoice and dev_v_message. The views run with the privileges of
--     the caller (SQL SECURITY INVOKER) and join a table of another service
--     (dev_payment, dev_app_user), which ADR 0009 forbids.
--   - The Android tables (dev_language, dev_screen, dev_text, ...) and their
--     views dev_v_image and dev_v_text: no service owns them (ADR 0009).
--   - simulator and monitoring: they never connect to the database.
--
-- The administrator of the server runs it, after creating the six accounts
-- with passwords that are never written in the repository:
--
--   CREATE USER 'amason_dev_auth_service'@'%' IDENTIFIED BY '...';
--   CREATE USER 'amason_dev_management_api'@'%' IDENTIFIED BY '...';
--   CREATE USER 'amason_dev_shipments_api'@'%' IDENTIFIED BY '...';
--   CREATE USER 'amason_dev_public_api'@'%' IDENTIFIED BY '...';
--   CREATE USER 'amason_dev_mail_service'@'%' IDENTIFIED BY '...';
--   CREATE USER 'amason_dev_files_service'@'%' IDENTIFIED BY '...';
--
-- Each service switches to its account in its own PR, once it runs on its
-- own. Until then the API keeps amason_dev_api (amason_dev_app_privileges.sql),
-- which this script does not touch.
--
-- It can run more than once. It also takes away the privileges of these
-- accounts that the list no longer gives, so run it again after a table moves
-- to another service, and after adding a table: until then no service can use
-- the new table. The last result lists the dev_ tables and views that no
-- account can use, to check none is missing by mistake.
--
-- Rollback: nothing uses the accounts until a service switches to them.
-- Point that service back to amason_dev_api, and drop the accounts:
--
--   DROP USER 'amason_dev_auth_service'@'%', ...;
-- =====================================================================

-- USE your_database;

SET @account_host = '%';

DROP TEMPORARY TABLE IF EXISTS service_account;
CREATE TEMPORARY TABLE service_account (
  service VARCHAR(40) NOT NULL PRIMARY KEY
);
INSERT INTO service_account (service) VALUES
  ('auth-service'),
  ('management-api'),
  ('shipments-api'),
  ('public-api'),
  ('mail-service'),
  ('files-service');

-- '*' means every service above. Table names without the prefix.
DROP TEMPORARY TABLE IF EXISTS service_grant;
CREATE TEMPORARY TABLE service_grant (
  service VARCHAR(40) NOT NULL,
  table_name VARCHAR(64) NOT NULL,
  access ENUM('owner', 'append', 'outbox', 'read') NOT NULL,
  PRIMARY KEY (service, table_name)
);
INSERT INTO service_grant (service, table_name, access) VALUES
  ('*', 'event', 'outbox'),
  ('*', 'province', 'read'),
  ('*', 'rate', 'read'),
  ('*', 'setting', 'read'),

  ('auth-service', 'app_user', 'owner'),
  ('auth-service', 'department', 'owner'),
  ('auth-service', 'permission', 'owner'),
  ('auth-service', 'role', 'owner'),
  ('auth-service', 'role_permission', 'owner'),
  ('auth-service', 'user_role', 'owner'),

  ('management-api', 'audit_log', 'append'),
  ('management-api', 'customer', 'owner'),
  ('management-api', 'delivery_note', 'owner'),
  ('management-api', 'document', 'owner'),
  ('management-api', 'document_permission', 'owner'),
  ('management-api', 'folder', 'owner'),
  ('management-api', 'folder_permission', 'owner'),
  ('management-api', 'invoice', 'owner'),
  ('management-api', 'product', 'owner'),
  ('management-api', 'province', 'owner'),
  ('management-api', 'rate', 'owner'),
  ('management-api', 'setting', 'owner'),
  ('management-api', 'supplier', 'owner'),
  ('management-api', 'v_customer', 'read'),

  ('shipments-api', 'alert', 'owner'),
  ('shipments-api', 'complaint', 'owner'),
  ('shipments-api', 'delivery', 'owner'),
  ('shipments-api', 'driver', 'owner'),
  ('shipments-api', 'driver_license', 'owner'),
  ('shipments-api', 'pickup_point', 'owner'),
  ('shipments-api', 'pickup_point_hours', 'owner'),
  ('shipments-api', 'route', 'owner'),
  ('shipments-api', 'route_stop', 'owner'),
  ('shipments-api', 'shipment', 'owner'),
  ('shipments-api', 'shipment_fulfilment', 'owner'),
  ('shipments-api', 'shipment_customer', 'owner'),
  ('shipments-api', 'shipment_user', 'owner'),
  ('shipments-api', 'shipment_collaborator', 'owner'),
  ('shipments-api', 'shipment_payment', 'owner'),
  ('shipments-api', 'shipment_status_history', 'owner'),
  ('shipments-api', 'vehicle', 'owner'),
  ('shipments-api', 'vehicle_assignment', 'owner'),
  ('shipments-api', 'vehicle_incident', 'owner'),
  ('shipments-api', 'vehicle_maintenance', 'owner'),
  ('shipments-api', 'vehicle_model', 'owner'),
  ('shipments-api', 'vehicle_position', 'owner'),
  ('shipments-api', 'vehicle_type', 'owner'),
  ('shipments-api', 'warehouse', 'owner'),
  ('shipments-api', 'warehouse_sector', 'owner'),
  ('shipments-api', 'v_delivery', 'read'),
  ('shipments-api', 'v_route', 'read'),
  ('shipments-api', 'v_shipment', 'read'),
  ('shipments-api', 'v_vehicle', 'read'),
  ('shipments-api', 'v_vehicle_incident', 'read'),
  ('shipments-api', 'v_vehicle_maintenance', 'read'),
  ('shipments-api', 'v_vehicle_position', 'read'),

  ('public-api', 'collaborator', 'owner'),
  ('public-api', 'commission', 'owner'),
  ('public-api', 'customer_order', 'owner'),
  ('public-api', 'logistics_application', 'owner'),
  ('public-api', 'order_line', 'owner'),
  ('public-api', 'payment', 'owner'),
  ('public-api', 'product_translation', 'owner'),
  ('public-api', 'sales_agreement', 'owner'),
  ('public-api', 'sales_negotiation_step', 'owner'),
  ('public-api', 'seller_payout', 'owner'),
  ('public-api', 'store_order_checkout', 'owner'),
  ('public-api', 'v_collaborator', 'read'),
  ('public-api', 'v_customer_order', 'read'),
  ('public-api', 'v_order_line', 'read'),
  ('public-api', 'v_sales_agreement', 'read'),
  ('public-api', 'v_seller_payout', 'read'),

  ('mail-service', 'message', 'owner'),
  ('mail-service', 'message_attachment', 'owner'),
  ('mail-service', 'message_recipient', 'owner');

DROP TEMPORARY TABLE IF EXISTS access_privilege;
CREATE TEMPORARY TABLE access_privilege (
  access VARCHAR(8) NOT NULL,
  privilege VARCHAR(8) NOT NULL,
  PRIMARY KEY (access, privilege)
);
INSERT INTO access_privilege (access, privilege) VALUES
  ('owner', 'SELECT'), ('owner', 'INSERT'), ('owner', 'UPDATE'), ('owner', 'DELETE'),
  ('append', 'SELECT'), ('append', 'INSERT'),
  ('outbox', 'SELECT'), ('outbox', 'INSERT'), ('outbox', 'UPDATE'),
  ('read', 'SELECT');

-- What each account must have, one row per privilege. A real table, not a
-- temporary one: MariaDB cannot open a temporary table twice in one query.
DROP TABLE IF EXISTS tmp_service_privilege;
CREATE TABLE tmp_service_privilege (
  grantee VARCHAR(100) NOT NULL,
  table_name VARCHAR(64) NOT NULL,
  privilege VARCHAR(8) NOT NULL,
  PRIMARY KEY (grantee, table_name, privilege)
);
INSERT IGNORE INTO tmp_service_privilege (grantee, table_name, privilege)
SELECT CONCAT('''amason_dev_', REPLACE(a.service, '-', '_'), '''@''', @account_host, ''''),
  CONCAT('dev_', g.table_name), p.privilege
FROM service_grant g
JOIN service_account a ON g.service IN (a.service, '*')
JOIN access_privilege p ON p.access = g.access;

-- 1. Check. The name of the constraint in the error says what is wrong.
DROP TEMPORARY TABLE IF EXISTS service_precheck;
CREATE TEMPORARY TABLE service_precheck (
  missing_accounts INT NOT NULL,
  unknown_services INT NOT NULL,
  missing_tables INT NOT NULL,
  wide_privileges INT NOT NULL,
  roles INT NOT NULL,
  CONSTRAINT service_precheck_account_missing CHECK (missing_accounts = 0),
  CONSTRAINT service_precheck_grant_names_an_unknown_service CHECK (unknown_services = 0),
  CONSTRAINT service_precheck_table_missing CHECK (missing_tables = 0),
  CONSTRAINT service_precheck_account_has_wider_privileges CHECK (wide_privileges = 0),
  CONSTRAINT service_precheck_account_has_roles CHECK (roles = 0)
);
INSERT INTO service_precheck SELECT
  (SELECT COUNT(*) FROM service_account a
    WHERE NOT EXISTS (SELECT 1 FROM mysql.user u
      WHERE u.User = CONCAT('amason_dev_', REPLACE(a.service, '-', '_')) AND u.Host = @account_host)),
  (SELECT COUNT(*) FROM service_grant g
    WHERE g.service <> '*' AND g.service NOT IN (SELECT service FROM service_account)),
  (SELECT COUNT(DISTINCT p.table_name) FROM tmp_service_privilege p
    WHERE p.table_name NOT IN (SELECT TABLE_NAME FROM information_schema.TABLES
      WHERE TABLE_SCHEMA = DATABASE())),
  (SELECT COUNT(*) FROM information_schema.USER_PRIVILEGES
    WHERE GRANTEE IN (SELECT DISTINCT grantee FROM tmp_service_privilege)
    AND PRIVILEGE_TYPE <> 'USAGE')
  + (SELECT COUNT(*) FROM information_schema.SCHEMA_PRIVILEGES
    WHERE GRANTEE IN (SELECT DISTINCT grantee FROM tmp_service_privilege)),
  (SELECT COUNT(*) FROM mysql.roles_mapping m JOIN service_account a
    ON m.User = CONCAT('amason_dev_', REPLACE(a.service, '-', '_')) AND m.Host = @account_host);
DROP TEMPORARY TABLE service_precheck;

-- 2. Take away what the list no longer gives, then give what it gives.
DELIMITER $$
BEGIN NOT ATOMIC
  FOR item IN (
    SELECT t.GRANTEE AS grantee, t.TABLE_NAME AS name, t.PRIVILEGE_TYPE AS privilege
    FROM information_schema.TABLE_PRIVILEGES t
    WHERE t.TABLE_SCHEMA = DATABASE()
      AND t.GRANTEE IN (SELECT DISTINCT grantee FROM tmp_service_privilege)
      AND NOT EXISTS (SELECT 1 FROM tmp_service_privilege p
        WHERE p.grantee = t.GRANTEE AND p.table_name = t.TABLE_NAME
        AND p.privilege = t.PRIVILEGE_TYPE)
  ) DO
    EXECUTE IMMEDIATE CONCAT('REVOKE ', item.privilege, ' ON `', DATABASE(), '`.`', item.name, '` FROM ', item.grantee);
  END FOR;
  FOR item IN (
    SELECT grantee, table_name AS name,
      GROUP_CONCAT(privilege ORDER BY privilege SEPARATOR ', ') AS allowed
    FROM tmp_service_privilege
    GROUP BY grantee, table_name
  ) DO
    EXECUTE IMMEDIATE CONCAT('GRANT ', item.allowed, ' ON `', DATABASE(), '`.`', item.name, '` TO ', item.grantee);
  END FOR;
END$$
DELIMITER ;

DROP TABLE tmp_service_privilege;

-- 3. Result: what each account can do, and the dev_ tables and views that no
--    account can use (the Android ones, dev_v_invoice and dev_v_message).
SELECT a.service, t.PRIVILEGE_TYPE AS privilege, COUNT(*) AS tables_and_views
FROM service_account a
JOIN information_schema.TABLE_PRIVILEGES t
  ON t.GRANTEE = CONCAT('''amason_dev_', REPLACE(a.service, '-', '_'), '''@''', @account_host, '''')
WHERE t.TABLE_SCHEMA = DATABASE()
GROUP BY a.service, t.PRIVILEGE_TYPE
ORDER BY a.service, t.PRIVILEGE_TYPE;

SELECT TABLE_NAME AS not_granted_to_any_service
FROM information_schema.TABLES
WHERE TABLE_SCHEMA = DATABASE() AND LEFT(TABLE_NAME, 4) = 'dev_'
  AND TABLE_NAME NOT IN (
    SELECT CONCAT('dev_', table_name) FROM service_grant
  )
ORDER BY TABLE_NAME;

DROP TEMPORARY TABLE service_grant;
DROP TEMPORARY TABLE access_privilege;
DROP TEMPORARY TABLE service_account;
