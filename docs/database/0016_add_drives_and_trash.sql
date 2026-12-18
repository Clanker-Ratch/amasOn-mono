-- =====================================================================
-- amasOn: Documents like Google Drive (#427)
--
-- Every employee gets a private drive: a top-level folder with
-- drive_owner_id set to them, and every folder inside it carries the same
-- value. Only its owner sees it, and whoever they share something with;
-- not even the administrator. Folders with drive_owner_id NULL are the
-- shared drives of departments and the company, as before. When an
-- employee leaves, the API moves their drive into the drive of their head
-- of department, in a folder named after them, and sets the head as owner.
--
-- Deleting a folder or a file now moves it to the trash: trashed_at and
-- trashed_by say when and by whom. The API lets them restore it for seven
-- days and deactivates the files after that (document.active = 0), as
-- deleting did before.
--
-- It can run more than once: the second time it changes nothing.
--
-- Run it before releasing the API of #427, which reads these columns.
--
-- Rollback: the private drives become top-level shared folders that only
-- the administrator sees, and what is in the trash reappears. Go back to
-- the previous API, make a backup first, and:
--
--   ALTER TABLE dev_document DROP FOREIGN KEY dev_fk_document_trashed_by,
--     DROP COLUMN trashed_by, DROP COLUMN trashed_at;
--   ALTER TABLE dev_folder DROP FOREIGN KEY dev_fk_folder_trashed_by,
--     DROP FOREIGN KEY dev_fk_folder_drive_owner_id,
--     DROP COLUMN trashed_by, DROP COLUMN trashed_at, DROP COLUMN drive_owner_id;
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_folder
  ADD COLUMN IF NOT EXISTS drive_owner_id INT NULL AFTER owner_id,
  ADD COLUMN IF NOT EXISTS trashed_at DATETIME NULL,
  ADD COLUMN IF NOT EXISTS trashed_by INT NULL,
  ADD KEY IF NOT EXISTS dev_fk_folder_drive_owner_id (drive_owner_id),
  ADD KEY IF NOT EXISTS dev_fk_folder_trashed_by (trashed_by),
  ADD CONSTRAINT dev_fk_folder_drive_owner_id FOREIGN KEY IF NOT EXISTS (drive_owner_id)
    REFERENCES dev_app_user (id),
  ADD CONSTRAINT dev_fk_folder_trashed_by FOREIGN KEY IF NOT EXISTS (trashed_by)
    REFERENCES dev_app_user (id) ON DELETE SET NULL;

ALTER TABLE dev_document
  ADD COLUMN IF NOT EXISTS trashed_at DATETIME NULL,
  ADD COLUMN IF NOT EXISTS trashed_by INT NULL,
  ADD KEY IF NOT EXISTS dev_fk_document_trashed_by (trashed_by),
  ADD CONSTRAINT dev_fk_document_trashed_by FOREIGN KEY IF NOT EXISTS (trashed_by)
    REFERENCES dev_app_user (id) ON DELETE SET NULL;

-- Result: the new columns of both tables.
SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME IN ('dev_folder', 'dev_document')
  AND COLUMN_NAME IN ('drive_owner_id', 'trashed_at', 'trashed_by')
ORDER BY TABLE_NAME, ORDINAL_POSITION;
