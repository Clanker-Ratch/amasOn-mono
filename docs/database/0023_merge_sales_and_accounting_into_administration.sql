-- =====================================================================
-- amasOn: merge Sales and Accounting into Administration (#481)
--
-- The PO decided on December 18, 2026 that sales and accounting are part
-- of Administration, not departments of their own. This script moves
-- everything of the departments "Comercial", "Ventas" and "Contabilidad"
-- (whichever exist) to "Administración" and then deletes them:
--
--   - employees (heads of department stay heads),
--   - roles: a role whose name already exists in Administración is merged
--     into it (its people, permissions and folder and document grants go
--     to that role); the others just change department,
--   - permissions, folders, alerts and manual sections of the department,
--   - folder and document grants to the department (0018), keeping the
--     highest access when Administración already had one.
--
-- Needs 0018. It runs in one transaction and can run more than once: the
-- second time there is nothing left to move. Run it with "stop on error"
-- on, the default in Workbench and in the command line client.
--
-- Rollback: it cannot be undone automatically, because it merges rows.
-- Make a backup first and restore it to go back.
-- =====================================================================

-- USE your_database;

-- The name of the constraint in the error says what is missing.
DROP TEMPORARY TABLE IF EXISTS merge_precheck;
CREATE TEMPORARY TABLE merge_precheck (
  administration_departments INT NOT NULL,
  CONSTRAINT merge_precheck_administration_department_missing CHECK (administration_departments = 1)
);
INSERT INTO merge_precheck SELECT
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Administración');
DROP TEMPORARY TABLE merge_precheck;

SET @administration = (SELECT id FROM dev_department WHERE name = 'Administración');

START TRANSACTION;

-- The departments that disappear.
DROP TEMPORARY TABLE IF EXISTS merged_department;
CREATE TEMPORARY TABLE merged_department (id INT PRIMARY KEY);
INSERT INTO merged_department
SELECT id FROM dev_department WHERE name IN ('Comercial', 'Ventas', 'Contabilidad');

-- Roles ---------------------------------------------------------------
-- Each role of a merged department and the role it becomes: the role of
-- Administración with the same name, else the first merged role with
-- that name, else itself.
DROP TEMPORARY TABLE IF EXISTS role_merge;
CREATE TEMPORARY TABLE role_merge (old_id INT PRIMARY KEY, new_id INT NOT NULL);
INSERT INTO role_merge (old_id, new_id)
SELECT r.id,
  COALESCE(
    (SELECT a.id FROM dev_role a WHERE a.department_id = @administration AND a.name = r.name),
    (SELECT MIN(o.id) FROM dev_role o
      WHERE o.name = r.name
        AND o.department_id IN (SELECT id FROM dev_department WHERE name IN ('Comercial', 'Ventas', 'Contabilidad'))))
FROM dev_role r
WHERE r.department_id IN (SELECT id FROM merged_department);

INSERT IGNORE INTO dev_user_role (user_id, role_id, assigned_by, assigned_at)
SELECT ur.user_id, m.new_id, ur.assigned_by, ur.assigned_at
FROM dev_user_role ur JOIN role_merge m ON m.old_id = ur.role_id
WHERE m.new_id <> m.old_id;

INSERT IGNORE INTO dev_role_permission (role_id, permission_id)
SELECT m.new_id, rp.permission_id
FROM dev_role_permission rp JOIN role_merge m ON m.old_id = rp.role_id
WHERE m.new_id <> m.old_id;

INSERT INTO dev_folder_permission (folder_id, role_id, access_level)
SELECT fp.folder_id, m.new_id, fp.access_level
FROM dev_folder_permission fp JOIN role_merge m ON m.old_id = fp.role_id
WHERE m.new_id <> m.old_id
ON DUPLICATE KEY UPDATE access_level =
  IF(VALUES(access_level) = 'edit', 'edit', dev_folder_permission.access_level);

INSERT INTO dev_document_permission (document_id, role_id, access_level)
SELECT dp.document_id, m.new_id, dp.access_level
FROM dev_document_permission dp JOIN role_merge m ON m.old_id = dp.role_id
WHERE m.new_id <> m.old_id
ON DUPLICATE KEY UPDATE access_level =
  IF(VALUES(access_level) = 'edit', 'edit', dev_document_permission.access_level);

-- document_permission has no cascade: its rows go first.
DELETE dp FROM dev_document_permission dp
JOIN role_merge m ON m.old_id = dp.role_id WHERE m.new_id <> m.old_id;
DELETE r FROM dev_role r
JOIN role_merge m ON m.old_id = r.id WHERE m.new_id <> m.old_id;
UPDATE dev_role SET department_id = @administration
WHERE department_id IN (SELECT id FROM merged_department);

-- People and the rest of the department -------------------------------
UPDATE dev_app_user SET department_id = @administration
WHERE department_id IN (SELECT id FROM merged_department);
UPDATE dev_permission SET department_id = @administration
WHERE department_id IN (SELECT id FROM merged_department);
UPDATE dev_folder SET department_id = @administration
WHERE department_id IN (SELECT id FROM merged_department);
UPDATE dev_alert SET department_id = @administration
WHERE department_id IN (SELECT id FROM merged_department);
UPDATE dev_manual_section SET department_id = @administration
WHERE department_id IN (SELECT id FROM merged_department);

-- Grants to the department (0018) -------------------------------------
UPDATE dev_folder_grant SET department_id = @administration
WHERE scope = 'department' AND department_id IN (SELECT id FROM merged_department);
UPDATE dev_document_grant SET department_id = @administration
WHERE scope = 'department' AND department_id IN (SELECT id FROM merged_department);
-- One grant per folder or document to Administración: the highest wins,
-- then the oldest.
DELETE g FROM dev_folder_grant g
JOIN dev_folder_grant k
  ON k.folder_id = g.folder_id AND k.scope = 'department' AND k.department_id = g.department_id
  AND (k.access_level + 0 > g.access_level + 0 OR (k.access_level = g.access_level AND k.id < g.id))
WHERE g.scope = 'department' AND g.department_id = @administration;
DELETE g FROM dev_document_grant g
JOIN dev_document_grant k
  ON k.document_id = g.document_id AND k.scope = 'department' AND k.department_id = g.department_id
  AND (k.access_level + 0 > g.access_level + 0 OR (k.access_level = g.access_level AND k.id < g.id))
WHERE g.scope = 'department' AND g.department_id = @administration;

DELETE FROM dev_department WHERE id IN (SELECT id FROM merged_department);

COMMIT;

DROP TEMPORARY TABLE role_merge;
DROP TEMPORARY TABLE merged_department;

-- Result --------------------------------------------------------------
SELECT d.name AS department,
  (SELECT COUNT(*) FROM dev_app_user u WHERE u.department_id = d.id) AS people,
  (SELECT COUNT(*) FROM dev_role r WHERE r.department_id = d.id) AS roles
FROM dev_department d ORDER BY d.name;
