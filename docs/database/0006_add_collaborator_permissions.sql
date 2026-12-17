-- =====================================================================
-- amasOn: permissions to admit collaborators (#297)
--
-- Adds the two permissions of docs/specification.md, "Marketplace and
-- collaborators":
--
--   - logistics.collaborators.approve, of logistics: the applications of
--     drivers and pickup points.
--   - marketplace.agreements.manage, of administration: the sellers and their
--     agreements.
--
-- It gives them to no role, because no permission is granted automatically.
-- The administrator passes every check anyway. Afterwards, give the first one
-- to the role of the logistics manager.
--
-- It does not add the other codes of #297: folders.manage is in
-- 0001_add_folder_management_permission.sql and billing.issue in
-- amason_dev_billing_permission.sql. The superadmin is the administrator, so
-- it has no permission of its own.
--
-- It only changes rows, in one transaction, and can run more than once. Run
-- it with "stop on error" on: if it stops before the end, close the
-- connection and nothing is changed. If your departments have other names,
-- change them in the two places below.
--
-- Rollback: it also takes the permissions away from the roles that have them.
--
--   DELETE rp FROM dev_role_permission rp
--   JOIN dev_permission p ON p.id = rp.permission_id
--   WHERE p.code IN ('logistics.collaborators.approve', 'marketplace.agreements.manage');
--   DELETE FROM dev_permission
--   WHERE code IN ('logistics.collaborators.approve', 'marketplace.agreements.manage');
-- =====================================================================

-- USE your_database;

-- The name of the constraint in the error says what is missing.
DROP TEMPORARY TABLE IF EXISTS collaborator_precheck;
CREATE TEMPORARY TABLE collaborator_precheck (
  logistics_departments INT NOT NULL,
  administration_departments INT NOT NULL,
  CONSTRAINT collaborator_precheck_logistics_department_missing CHECK (logistics_departments = 1),
  CONSTRAINT collaborator_precheck_administration_department_missing CHECK (administration_departments = 1)
);
INSERT INTO collaborator_precheck SELECT
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Logística'),
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Administración');
DROP TEMPORARY TABLE collaborator_precheck;

START TRANSACTION;

INSERT INTO dev_permission (code, description, department_id)
SELECT 'logistics.collaborators.approve', 'Aprobar, rechazar y revocar repartidores y puntos de recogida externos', id
FROM dev_department WHERE name = 'Logística'
ON DUPLICATE KEY UPDATE department_id = VALUES(department_id);

INSERT INTO dev_permission (code, description, department_id)
SELECT 'marketplace.agreements.manage', 'Validar vendedores y gestionar sus acuerdos', id
FROM dev_department WHERE name = 'Administración'
ON DUPLICATE KEY UPDATE department_id = VALUES(department_id);

COMMIT;

-- Result --------------------------------------------------------------
SELECT p.code AS permission, COALESCE(d.name, '(any)') AS department,
  GROUP_CONCAT(r.name ORDER BY r.name SEPARATOR ', ') AS roles
FROM dev_permission p
LEFT JOIN dev_department d ON d.id = p.department_id
LEFT JOIN dev_role_permission rp ON rp.permission_id = p.id
LEFT JOIN dev_role r ON r.id = rp.role_id
WHERE p.code IN ('logistics.collaborators.approve', 'marketplace.agreements.manage', 'folders.manage', 'billing.issue')
GROUP BY p.id, p.code, d.name;
