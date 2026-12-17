-- =====================================================================
-- amasOn: audit log entries for processes (#240, AUD-03)
--
-- The audit log also records the processes employees and administrators
-- start and abandon and the procedures that fail. This script adds three
-- values to `dev_audit_log.action`: `started`, `abandoned` and `failed`. The
-- block goes in `entity` and the process and its detail in `data_after`
-- (JSON), so no column is added.
--
-- It only widens an ENUM (the old values keep their position and meaning),
-- so the old code keeps working and the script can run more than once.
--
-- Rollback: first delete or rewrite the rows with the new values, which
-- would break the narrower ENUM (make a backup before), then run this same
-- statement without the three new values.
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_audit_log
  MODIFY COLUMN action ENUM('create', 'update', 'delete', 'read', 'login', 'login_failed', 'download',
                            'started', 'abandoned', 'failed') NOT NULL;
