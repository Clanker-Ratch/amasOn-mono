-- =====================================================================
-- amasOn: permissions of customer service and accounting in dev
--
-- Superseded: 0023 merges Contabilidad and Comercial into Administración
-- (#481). Do not run this script again: it would create Contabilidad.
--
-- The API accepts a permission only if it has no department or it is the
-- department of the employee. This script makes the data follow the
-- "Department rule" of docs/specification.md:
--
--   - Customer service can see tracking: tracking.view stops belonging to
--     logistics. A role still has to grant it.
--   - Accounting exists, sees whether a shipment is delivered and does the
--     invoicing. Sales loses invoices.manage.
--
-- It only changes rows, in one transaction, and can run more than once. Run
-- it with "stop on error" on, the default in Workbench and in the command
-- line client: if it stops before the end, close the connection and nothing
-- is changed.
--
-- It does not give the new role to anybody. Afterwards, move each accounting
-- employee to the department and assign them the role.
-- =====================================================================

-- USE your_database;

-- The name of the constraint in the error says what is missing.
DROP TEMPORARY TABLE IF EXISTS permission_precheck;
CREATE TEMPORARY TABLE permission_precheck (
  known_permissions INT NOT NULL,
  sales_departments INT NOT NULL,
  administrators INT NOT NULL,
  CONSTRAINT permission_precheck_permission_missing CHECK (known_permissions = 2),
  CONSTRAINT permission_precheck_sales_department_missing CHECK (sales_departments = 1),
  CONSTRAINT permission_precheck_active_admin_missing CHECK (administrators > 0)
);
INSERT INTO permission_precheck SELECT
  (SELECT COUNT(*) FROM dev_permission WHERE code IN ('tracking.view', 'invoices.manage')),
  (SELECT COUNT(*) FROM dev_department WHERE name = 'Comercial'),
  (SELECT COUNT(*) FROM dev_app_user WHERE type = 'admin' AND active = 1);
DROP TEMPORARY TABLE permission_precheck;

START TRANSACTION;

-- Customer service ----------------------------------------------------
UPDATE dev_permission SET department_id = NULL WHERE code = 'tracking.view';

-- Accounting ----------------------------------------------------------
INSERT INTO dev_department (name, description)
SELECT 'Contabilidad', 'Facturación y cobros' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_department WHERE name = 'Contabilidad');
SET @accounting = (SELECT id FROM dev_department WHERE name = 'Contabilidad');

INSERT INTO dev_role (name, department_id, description, created_by)
SELECT 'Contable', @accounting, 'Facturas, cobros y estado de entrega de los envíos',
  (SELECT MIN(id) FROM dev_app_user WHERE type = 'admin' AND active = 1) FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_role WHERE name = 'Contable' AND department_id = @accounting);
SET @accountant = (SELECT id FROM dev_role WHERE name = 'Contable' AND department_id = @accounting);

INSERT INTO dev_permission (code, description, department_id)
VALUES ('shipments.view_delivery', 'Ver si un envío está entregado', @accounting)
ON DUPLICATE KEY UPDATE department_id = @accounting;
UPDATE dev_permission SET department_id = @accounting WHERE code = 'invoices.manage';

INSERT INTO dev_role_permission (role_id, permission_id)
SELECT @accountant, p.id FROM dev_permission p
WHERE p.code IN ('shipments.view_delivery', 'invoices.manage')
  AND NOT EXISTS (SELECT 1 FROM dev_role_permission rp WHERE rp.role_id = @accountant AND rp.permission_id = p.id);

-- Sales ---------------------------------------------------------------
DELETE rp FROM dev_role_permission rp
JOIN dev_role r ON r.id = rp.role_id
JOIN dev_department d ON d.id = r.department_id
JOIN dev_permission p ON p.id = rp.permission_id
WHERE d.name = 'Comercial' AND p.code = 'invoices.manage';
UPDATE dev_department SET description = 'Clientes y pedidos'
WHERE name = 'Comercial' AND description = 'Clientes, pedidos y facturación';
UPDATE dev_role r JOIN dev_department d ON d.id = r.department_id
SET r.description = 'Clientes y pedidos'
WHERE d.name = 'Comercial' AND r.description = 'Clientes, pedidos y facturas';

COMMIT;

-- Result --------------------------------------------------------------
SELECT p.code AS permission, COALESCE(d.name, '(any)') AS department,
  GROUP_CONCAT(r.name ORDER BY r.name SEPARATOR ', ') AS roles
FROM dev_permission p
LEFT JOIN dev_department d ON d.id = p.department_id
LEFT JOIN dev_role_permission rp ON rp.permission_id = p.id
LEFT JOIN dev_role r ON r.id = rp.role_id
WHERE p.code IN ('tracking.view', 'shipments.view_delivery', 'invoices.manage')
GROUP BY p.id, p.code, d.name;
