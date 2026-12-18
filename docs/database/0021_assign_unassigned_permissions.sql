-- =====================================================================
-- amasOn: permissions that the API checks and no role had (#62, #238,
-- #234, #235, #245)
--
--   - orders.manage (any department): register, edit and cancel orders.
--     Given to every role of Ventas and Administración.
--   - payouts.manage (Administración): see the pending payouts to sellers,
--     their history and mark them as paid. Given to every role of
--     Administración, like billing.issue.
--   - marketplace.agreements.manage (0006 creates it and gives it to nobody):
--     given to every role of Administración.
--   - logistics.collaborators.approve (0006, same): given to the roles of
--     Logística whose name contains "jefe" (the logistics boss). Without it
--     nobody receives the alerts of driver and pickup point applications.
--
-- It can run more than once. Needs 0006. Run the SELECT at the end and check
-- that each permission has the roles you expect.
--
-- Rollback:
--   DELETE rp FROM dev_role_permission rp JOIN dev_permission p ON p.id = rp.permission_id
--   WHERE p.code IN ('orders.manage', 'payouts.manage');
--   DELETE FROM dev_permission WHERE code IN ('orders.manage', 'payouts.manage');
--   (the two grants of 0006 permissions are removed the same way, by code)
-- =====================================================================

-- USE your_database;

DROP TEMPORARY TABLE IF EXISTS permissions_precheck;
CREATE TEMPORARY TABLE permissions_precheck (
  administration_departments INT NOT NULL,
  logistics_departments INT NOT NULL,
  sales_departments INT NOT NULL,
  CONSTRAINT permissions_precheck_administration_department_missing CHECK (administration_departments = 1),
  CONSTRAINT permissions_precheck_logistics_department_missing CHECK (logistics_departments = 1),
  CONSTRAINT permissions_precheck_sales_department_missing CHECK (sales_departments = 1)
);
INSERT INTO permissions_precheck SELECT
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Administración'),
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Logística'),
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Ventas');
DROP TEMPORARY TABLE permissions_precheck;

START TRANSACTION;

SET @administration = (SELECT id FROM dev_department WHERE name = 'Administración');
SET @logistics = (SELECT id FROM dev_department WHERE name = 'Logística');
SET @sales = (SELECT id FROM dev_department WHERE name = 'Ventas');

INSERT INTO dev_permission (code, description, department_id)
VALUES ('orders.manage', 'Registrar, editar y cancelar pedidos', NULL)
ON DUPLICATE KEY UPDATE description = VALUES(description);

INSERT INTO dev_permission (code, description, department_id)
VALUES ('payouts.manage',
  'Ver pagos pendientes a vendedores, su historial y marcarlos como pagados', @administration)
ON DUPLICATE KEY UPDATE department_id = @administration;

INSERT IGNORE INTO dev_role_permission (role_id, permission_id)
SELECT r.id, p.id FROM dev_role r JOIN dev_permission p ON p.code = 'orders.manage'
WHERE r.department_id IN (@sales, @administration);

INSERT IGNORE INTO dev_role_permission (role_id, permission_id)
SELECT r.id, p.id FROM dev_role r JOIN dev_permission p
  ON p.code IN ('payouts.manage', 'marketplace.agreements.manage')
WHERE r.department_id = @administration;

INSERT IGNORE INTO dev_role_permission (role_id, permission_id)
SELECT r.id, p.id FROM dev_role r JOIN dev_permission p ON p.code = 'logistics.collaborators.approve'
WHERE r.department_id = @logistics AND LOWER(r.name) LIKE '%jefe%';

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
