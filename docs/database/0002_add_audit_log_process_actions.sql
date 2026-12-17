-- =====================================================================
-- amasOn: process actions in the audit log (#305)
--
-- The log records processes started and abandoned and failed procedures
-- (docs/specification.md, "Security, permissions and audit"). This script adds
-- 'started', 'abandoned' and 'failed' at the end of the ENUM of
-- dev_audit_log.action. The existing values keep their order, so no row
-- changes and the current code keeps working.
--
-- The database team runs it after 0001_add_folder_management_permission.sql.
-- Neither script needs the other.
--
-- It can run more than once: the second time it changes nothing. Do not run
-- it again after a later script that adds more values: it would remove them.
--
-- Rollback: only the database team runs it. Rows that already use the new
-- values block it, because the log is never rewritten. Make a backup and check
-- that this returns 0:
--
--   SELECT COUNT(*) FROM dev_audit_log
--   WHERE action IN ('started', 'abandoned', 'failed');
--
-- Then, in strict mode (without it MariaDB empties those rows instead of
-- stopping):
--
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',STRICT_ALL_TABLES');
--   ALTER TABLE dev_audit_log MODIFY COLUMN action
--     ENUM('create','update','delete','read','login','login_failed','download') NOT NULL;
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_audit_log MODIFY COLUMN action
  ENUM('create','update','delete','read','login','login_failed','download','started','abandoned','failed') NOT NULL;

-- Result: the list must end in 'started','abandoned','failed'.
SELECT COLUMN_TYPE, IS_NULLABLE
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_audit_log' AND COLUMN_NAME = 'action';
