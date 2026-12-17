-- =====================================================================
-- amasOn: privileges of the API account in dev
--
-- The API must not be able to change the audit log (docs/specification.md,
-- "Security, permissions and audit"). MariaDB cannot take one table out of a
-- privilege granted on the whole database, so the API needs its own account,
-- with privileges table by table:
--
--   - dev_audit_log and dev_activity_log: SELECT and INSERT only.
--   - The other dev_ tables: SELECT, INSERT, UPDATE and DELETE.
--   - The dev_ views: SELECT.
--
-- It cannot create, alter or drop anything. Keep the current account for
-- changes to the structure.
--
-- The administrator of the server runs it, after creating the account with a
-- password that is never written in the repository:
--
--   CREATE USER 'amason_dev_api'@'%' IDENTIFIED BY '...';
--
-- Run it again after adding a table or a view: until then the API cannot use
-- it. Running it twice changes nothing.
-- =====================================================================

-- USE your_database;

SET @api_user = 'amason_dev_api';
SET @api_host = '%';

-- 1. Check the account. The name of the constraint in the error says what is
--    wrong. Wider privileges would make the ones below useless.
DROP TEMPORARY TABLE IF EXISTS api_precheck;
CREATE TEMPORARY TABLE api_precheck (
  accounts INT NOT NULL,
  audit_tables INT NOT NULL,
  wide_privileges INT NOT NULL,
  roles INT NOT NULL,
  audit_changes INT NOT NULL,
  CONSTRAINT api_precheck_account_missing CHECK (accounts = 1),
  CONSTRAINT api_precheck_audit_table_missing CHECK (audit_tables = 1),
  CONSTRAINT api_precheck_account_has_wider_privileges CHECK (wide_privileges = 0),
  CONSTRAINT api_precheck_account_has_roles CHECK (roles = 0),
  CONSTRAINT api_precheck_account_can_change_the_audit_log CHECK (audit_changes = 0)
);
SET @grantee = CONCAT('''', @api_user, '''@''', @api_host, '''');
INSERT INTO api_precheck SELECT
  (SELECT COUNT(*) FROM mysql.user WHERE User = @api_user AND Host = @api_host),
  (SELECT COUNT(*) FROM information_schema.TABLES
    WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_audit_log'),
  (SELECT COUNT(*) FROM information_schema.USER_PRIVILEGES
    WHERE GRANTEE = @grantee AND PRIVILEGE_TYPE <> 'USAGE')
  + (SELECT COUNT(*) FROM information_schema.SCHEMA_PRIVILEGES WHERE GRANTEE = @grantee),
  (SELECT COUNT(*) FROM mysql.roles_mapping WHERE User = @api_user AND Host = @api_host),
  (SELECT COUNT(*) FROM information_schema.TABLE_PRIVILEGES
    WHERE GRANTEE = @grantee AND TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_audit_log'
    AND PRIVILEGE_TYPE NOT IN ('SELECT', 'INSERT'));
DROP TEMPORARY TABLE api_precheck;

-- 2. Give the privileges.
DELIMITER $$
BEGIN NOT ATOMIC
  FOR item IN (
    SELECT TABLE_NAME AS name,
      CASE
        WHEN TABLE_TYPE = 'VIEW' THEN 'SELECT'
        WHEN TABLE_NAME IN ('dev_audit_log', 'dev_activity_log') THEN 'SELECT, INSERT'
        ELSE 'SELECT, INSERT, UPDATE, DELETE'
      END AS allowed
    FROM information_schema.TABLES
    WHERE TABLE_SCHEMA = DATABASE() AND LEFT(TABLE_NAME, 4) = 'dev_'
      AND TABLE_TYPE IN ('BASE TABLE', 'VIEW')
  ) DO
    EXECUTE IMMEDIATE CONCAT('GRANT ', item.allowed, ' ON `', DATABASE(), '`.`', item.name, '` TO ', @grantee);
  END FOR;
END$$
DELIMITER ;

-- 3. Result: dev_audit_log must show only INSERT and SELECT.
SELECT privileges, COUNT(*) AS tables_and_views,
  IF(SUM(TABLE_NAME = 'dev_audit_log') > 0, 'yes', '') AS includes_audit_log
FROM (
  SELECT TABLE_NAME, GROUP_CONCAT(PRIVILEGE_TYPE ORDER BY PRIVILEGE_TYPE SEPARATOR ', ') AS privileges
  FROM information_schema.TABLE_PRIVILEGES
  WHERE GRANTEE = @grantee AND TABLE_SCHEMA = DATABASE()
  GROUP BY TABLE_NAME
) AS granted
GROUP BY privileges;
