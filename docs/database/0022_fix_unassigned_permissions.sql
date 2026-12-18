-- =====================================================================
-- amasOn: corrects 0021 before it is run (#243, review of PR 462)
--
-- 0021 must NOT be run: its pre-check looks for a department "Ventas" (the
-- repo calls it "Comercial") and it grants to roles whose name contains
-- "jefe" (the logistics manager role is "Gestor de logística"). This script
-- does the whole job of 0021 with the decisions of the review:
--
--   - orders.manage (no department): administration only, as the specification
--     says. If 0021 gave it to sales roles, this script takes those grants away.
--   - payouts.manage (Administración): every role of Administración.
--   - marketplace.agreements.manage (0006): every role of Administración.
--   - logistics.collaborators.approve (0006): only the role
--     "Gestor de logística". The script fails if that role is missing.
--
-- It can run more than once. Needs 0006. Run the SELECT at the end and check
-- that each permission has the roles you expect.
--
-- Rollback:
--   DELETE rp FROM dev_role_permission rp JOIN dev_permission p ON p.id = rp.permission_id
--   WHERE p.code IN ('orders.manage', 'payouts.manage', 'marketplace.agreements.manage',
--     'logistics.collaborators.approve');
--   DELETE FROM dev_permission WHERE code IN ('orders.manage', 'payouts.manage');
-- =====================================================================

-- USE your_database;

-- The name of the constraint in the error says what is missing.
DROP TEMPORARY TABLE IF EXISTS permissions_precheck;
CREATE TEMPORARY TABLE permissions_precheck (
  administration_departments INT NOT NULL,
  logistics_manager_roles INT NOT NULL,
  CONSTRAINT permissions_precheck_administration_department_missing CHECK (administration_departments = 1),
  CONSTRAINT permissions_precheck_logistics_manager_role_missing CHECK (logistics_manager_roles = 1)
);
INSERT INTO permissions_precheck SELECT
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Administración'),
  (SELECT COUNT(*) FROM dev_role r JOIN dev_department d ON d.id = r.department_id
    WHERE d.name = 'Logística' AND r.name = 'Gestor de logística');
DROP TEMPORARY TABLE permissions_precheck;

START TRANSACTION;

SET @administration = (SELECT id FROM dev_department WHERE name = 'Administración');
SET @logistics_manager = (SELECT r.id FROM dev_role r JOIN dev_department d ON d.id = r.department_id
  WHERE d.name = 'Logística' AND r.name = 'Gestor de logística');

INSERT INTO dev_permission (code, description, department_id)
VALUES ('orders.manage', 'Registrar, editar y cancelar pedidos', NULL)
ON DUPLICATE KEY UPDATE description = VALUES(description);

INSERT INTO dev_permission (code, description, department_id)
VALUES ('payouts.manage',
  'Ver pagos pendientes a vendedores, su historial y marcarlos como pagados', @administration)
ON DUPLICATE KEY UPDATE department_id = @administration;

-- Takes away what 0021 may have given to roles outside administration.
DELETE rp FROM dev_role_permission rp
JOIN dev_permission p ON p.id = rp.permission_id
JOIN dev_role r ON r.id = rp.role_id
WHERE p.code = 'orders.manage' AND r.department_id <> @administration;

INSERT IGNORE INTO dev_role_permission (role_id, permission_id)
SELECT r.id, p.id FROM dev_role r JOIN dev_permission p
  ON p.code IN ('orders.manage', 'payouts.manage', 'marketplace.agreements.manage')
WHERE r.department_id = @administration;

INSERT IGNORE INTO dev_role_permission (role_id, permission_id)
SELECT @logistics_manager, p.id FROM dev_permission p WHERE p.code = 'logistics.collaborators.approve';

COMMIT;

-- Result --------------------------------------------------------------
SELECT p.code AS permission, COALESCE(d.name, '(any)') AS department,
  GROUP_CONCAT(r.name ORDER BY r.name SEPARATOR ', ') AS roles
FROM dev_permission p
LEFT JOIN dev_department d ON d.id = p.department_id
LEFT JOIN dev_role_permission rp ON rp.permission_id = p.id
LEFT JOIN dev_role r ON r.id = rp.role_id
WHERE p.code IN ('orders.manage', 'payouts.manage', 'marketplace.agreements.manage',
  'logistics.collaborators.approve')
GROUP BY p.id, p.code, d.name;
