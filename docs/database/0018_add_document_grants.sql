-- =====================================================================
-- amasOn: give a folder or a file to a person, a department or the whole
-- company (#406)
--
-- Until now Documents only granted access through roles
-- (dev_folder_permission, dev_document_permission). The Product Owner asked
-- for three simpler choices in the permissions dialog: one person, everyone
-- in a department, or everyone in the company. These two tables hold them:
--
--   scope 'user'       -> user_id is set, department_id is NULL
--   scope 'department' -> department_id is set, user_id is NULL
--   scope 'company'    -> both are NULL: every active employee
--
-- The role tables stay as they are and keep working: access is the highest
-- level any of them gives. A document with rows in dev_document_permission
-- or dev_document_grant uses only its own list, as before.
--
-- The API replaces a folder's or a document's whole list at once while it
-- holds a lock on the folder, so it never writes the same person, department
-- or "company" twice. A NULL column cannot be part of a unique key in
-- MariaDB, so the tables use an `id` key instead.
--
-- It can run more than once: the second time it changes nothing. If the API
-- uses its own account, run amason_dev_app_privileges.sql again afterwards:
-- until then that account cannot use the new tables.
--
-- Run it before releasing the API of #406, which reads both tables to list
-- folders and documents.
--
-- Rollback: every grant made with these three choices is lost; role grants
-- are untouched. Go back to the previous API, make a backup first, and:
--
--   DROP TABLE dev_document_grant;
--   DROP TABLE dev_folder_grant;
-- =====================================================================

-- USE your_database;

CREATE TABLE IF NOT EXISTS dev_folder_grant (
  id INT NOT NULL AUTO_INCREMENT,
  folder_id INT NOT NULL,
  scope ENUM('user', 'department', 'company') NOT NULL,
  user_id INT NULL,
  department_id INT NULL,
  access_level ENUM('view', 'edit') NOT NULL DEFAULT 'view',
  PRIMARY KEY (id),
  KEY dev_fk_folder_grant_folder_id (folder_id),
  KEY dev_fk_folder_grant_user_id (user_id),
  KEY dev_fk_folder_grant_department_id (department_id),
  CONSTRAINT dev_chk_folder_grant_scope CHECK (
    (scope = 'user' AND user_id IS NOT NULL AND department_id IS NULL)
    OR (scope = 'department' AND department_id IS NOT NULL AND user_id IS NULL)
    OR (scope = 'company' AND user_id IS NULL AND department_id IS NULL)),
  CONSTRAINT dev_fk_folder_grant_folder_id FOREIGN KEY (folder_id)
    REFERENCES dev_folder (id) ON DELETE CASCADE,
  CONSTRAINT dev_fk_folder_grant_user_id FOREIGN KEY (user_id)
    REFERENCES dev_app_user (id) ON DELETE CASCADE,
  CONSTRAINT dev_fk_folder_grant_department_id FOREIGN KEY (department_id)
    REFERENCES dev_department (id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS dev_document_grant (
  id INT NOT NULL AUTO_INCREMENT,
  document_id INT NOT NULL,
  scope ENUM('user', 'department', 'company') NOT NULL,
  user_id INT NULL,
  department_id INT NULL,
  access_level ENUM('view', 'edit') NOT NULL DEFAULT 'view',
  PRIMARY KEY (id),
  KEY dev_fk_document_grant_document_id (document_id),
  KEY dev_fk_document_grant_user_id (user_id),
  KEY dev_fk_document_grant_department_id (department_id),
  CONSTRAINT dev_chk_document_grant_scope CHECK (
    (scope = 'user' AND user_id IS NOT NULL AND department_id IS NULL)
    OR (scope = 'department' AND department_id IS NOT NULL AND user_id IS NULL)
    OR (scope = 'company' AND user_id IS NULL AND department_id IS NULL)),
  CONSTRAINT dev_fk_document_grant_document_id FOREIGN KEY (document_id)
    REFERENCES dev_document (id) ON DELETE CASCADE,
  CONSTRAINT dev_fk_document_grant_user_id FOREIGN KEY (user_id)
    REFERENCES dev_app_user (id) ON DELETE CASCADE,
  CONSTRAINT dev_fk_document_grant_department_id FOREIGN KEY (department_id)
    REFERENCES dev_department (id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Result: six columns in each table.
SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME IN ('dev_folder_grant', 'dev_document_grant')
ORDER BY TABLE_NAME, ORDINAL_POSITION;
