-- =====================================================================
-- amasOn: the administration department issues delivery notes and invoices
--
-- PO decision (2026-12-16, #205): every employee of administration creates
-- delivery notes and invoices by hand. This script adds the permission
-- `billing.issue`, makes it belong to administration and gives it to every
-- role of that department. The administrator passes every check anyway.
-- There is no separate accounting department for billing (PO, same day),
-- so the old `invoices.manage` permission is retired.
--
-- It only changes rows, in one transaction, and can run more than once. Run
-- it with "stop on error" on, the default in Workbench and in the command
-- line client: if it stops before the end, close the connection and nothing
-- is changed. If your administration department has another name, change
-- 'Administración' in the two places below.
-- =====================================================================

-- USE your_database;

-- The name of the constraint in the error says what is missing.
DROP TEMPORARY TABLE IF EXISTS billing_precheck;
CREATE TEMPORARY TABLE billing_precheck (
  administration_departments INT NOT NULL,
  CONSTRAINT billing_precheck_administration_department_missing CHECK (administration_departments = 1)
);
INSERT INTO billing_precheck
SELECT (SELECT COUNT(*) FROM dev_department WHERE name = 'Administración');
DROP TEMPORARY TABLE billing_precheck;

START TRANSACTION;

SET @administration = (SELECT id FROM dev_department WHERE name = 'Administración');

INSERT INTO dev_permission (code, description, department_id)
VALUES ('billing.issue', 'Crear albaranes y facturas a mano', @administration)
ON DUPLICATE KEY UPDATE department_id = @administration;

INSERT INTO dev_role_permission (role_id, permission_id)
SELECT r.id, p.id FROM dev_role r JOIN dev_permission p ON p.code = 'billing.issue'
WHERE r.department_id = @administration
  AND NOT EXISTS (SELECT 1 FROM dev_role_permission rp WHERE rp.role_id = r.id AND rp.permission_id = p.id);

-- Retire invoices.manage: no route checks it.
DELETE rp FROM dev_role_permission rp
JOIN dev_permission p ON p.id = rp.permission_id
WHERE p.code = 'invoices.manage';
DELETE FROM dev_permission WHERE code = 'invoices.manage';

COMMIT;

-- Result --------------------------------------------------------------
SELECT p.code AS permission, COALESCE(d.name, '(any)') AS department,
  GROUP_CONCAT(r.name ORDER BY r.name SEPARATOR ', ') AS roles
FROM dev_permission p
LEFT JOIN dev_department d ON d.id = p.department_id
LEFT JOIN dev_role_permission rp ON rp.permission_id = p.id
LEFT JOIN dev_role r ON r.id = rp.role_id
WHERE p.code IN ('billing.issue', 'invoices.manage')
GROUP BY p.id, p.code, d.name;
