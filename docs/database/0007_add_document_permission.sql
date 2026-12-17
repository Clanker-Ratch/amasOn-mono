-- =====================================================================
-- amasOn: permissions of a single file in Documents (#293)
--
-- dev_document_permission has one row for each role that may view or edit a
-- document. A document without rows uses the permissions of its folder
-- (dev_folder_permission), so nothing changes for the existing ones.
--
-- A role named here cannot be deleted, unlike in dev_folder_permission.
-- Losing its last row would return the document to the permissions of the
-- folder, and open it to more people, without anyone deciding it.
--
-- It can run more than once: the second time it changes nothing. If the API
-- uses its own account, run amason_dev_app_privileges.sql again afterwards:
-- until then that account cannot use the new table.
--
-- Run it as soon as the PR is merged: the new API reads this table to list
-- and download documents.
--
-- Rollback: it returns every document to the permissions of its folder, and
-- the API of #293 stops listing and downloading documents. Go back to the
-- previous API and make a backup first, and:
--
--   DROP TABLE dev_document_permission;
-- =====================================================================

-- USE your_database;

CREATE TABLE IF NOT EXISTS dev_document_permission (
  document_id INT NOT NULL,
  role_id INT NOT NULL,
  access_level ENUM('view', 'edit') NOT NULL DEFAULT 'view',
  PRIMARY KEY (document_id, role_id),
  KEY dev_fk_document_permission_role_id (role_id),
  CONSTRAINT dev_fk_document_permission_document_id FOREIGN KEY (document_id)
    REFERENCES dev_document (id) ON DELETE CASCADE,
  CONSTRAINT dev_fk_document_permission_role_id FOREIGN KEY (role_id)
    REFERENCES dev_role (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Result: three columns.
SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_document_permission'
ORDER BY ORDINAL_POSITION;
