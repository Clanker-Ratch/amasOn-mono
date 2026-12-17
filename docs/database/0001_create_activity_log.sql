-- =====================================================================
-- amasOn: activity log of the superadmin (#240, AUD-03)
--
-- Creates `dev_activity_log`: the processes people start and abandon and the
-- procedures that fail, for every employee and administrator. Customers are
-- never stored (the API only inserts rows of active `employee` and `admin`
-- users). Rows are only inserted, like `dev_audit_log`.
--
-- It only creates a table, so it can run more than once. It does not create
-- the permission row `superadmin.log`: that script belongs to #297 and the
-- database team gives the code to the superadmin role there.
--
-- Rollback: DROP TABLE dev_activity_log; (it only holds the log, which would
-- be lost, so make a backup first).
--
-- After it, run amason_dev_app_privileges.sql again so the API account gets
-- only SELECT and INSERT on the new table.
-- =====================================================================

-- USE your_database;

CREATE TABLE IF NOT EXISTS dev_activity_log (
  id BIGINT NOT NULL AUTO_INCREMENT,
  user_id INT NOT NULL,
  kind ENUM('started', 'abandoned', 'failed') NOT NULL,
  block VARCHAR(50) NOT NULL,
  process VARCHAR(100) NOT NULL,
  detail VARCHAR(255) NULL,
  occurred_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
  PRIMARY KEY (id),
  KEY idx_activity_log_user_time (user_id, occurred_at),
  KEY idx_activity_log_block_time (block, occurred_at),
  KEY idx_activity_log_time (occurred_at),
  CONSTRAINT fk_activity_log_user_id FOREIGN KEY (user_id) REFERENCES dev_app_user (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
