-- =====================================================================
-- amasOn: one test account for each area of the web (#287)
--
-- Why this script changed: issue #287 was misunderstood. The first version
-- of 0008 (PR #352) created one database user per service, but what #287
-- needed was a test account of the web for each area, so that every view can
-- be opened and checked. That first version was not lost: it moved to
-- 0011_add_service_database_users.sql with the same grants, and the table
-- ownership check of CI still reads it.
--
-- THIS SCRIPT LOADS TEST DATA. The accounts, names and tax IDs are invented.
-- Each account opens one view of the web after logging in:
--
--   demo.gestion@amason.com     employee of Administración, role Administrativo  -> /app
--   demo.logistica@amason.com   employee of Logística, role Gestor de logística  -> /app/shipments
--   demo.repartidor@amason.com  employee of Logística, role Repartidor, driver   -> /driver
--   demo.punto@amason.com       employee, account of "Punto amasOn Centro"       -> /pickup-point
--   demo.vendedor@amason.test   collaborator with an agreement in force          -> /seller
--   demo.cliente@amason.test    customer with a customer record                  -> /account
--
-- No password is written here: every account starts with the password of
-- logistica@amason.com, whose hash is copied. A second run keeps the password
-- each account has by then.
--
-- The driver has no route: the driver view opens empty until a route is
-- confirmed for that driver. The seller's contract is a document record
-- without a file, in the folder "Test contracts", and its agreement is signed
-- by the first active administrator.
--
-- It needs, and checks before changing anything (the name of the constraint
-- in the error says what is missing): an active administrator, the account
-- logistica@amason.com, the departments Administración and Logística, the
-- roles Administrativo, Gestor de logística and Repartidor in them, and the
-- own pickup point "Punto amasOn Centro" without another account.
--
-- It can run more than once: every row is found by its email or tax ID, and
-- a second run adds nothing twice. It is one transaction: if it stops before
-- the end, close the connection and nothing is changed. Run it with "stop on
-- error" on and the connection in utf8mb4 (the names have accents).
--
-- Rollback: make a backup first. The pickup point goes back to having no
-- account; the agreement, its step and its contract go with the collaborator:
--
--   SET @accounts = 'demo.gestion@amason.com,demo.logistica@amason.com,demo.repartidor@amason.com,demo.punto@amason.com,demo.vendedor@amason.test,demo.cliente@amason.test';
--   UPDATE dev_pickup_point SET user_id = NULL WHERE user_id IN (SELECT id FROM dev_app_user WHERE FIND_IN_SET(email, @accounts));
--   DELETE s FROM dev_sales_negotiation_step s JOIN dev_sales_agreement a ON a.id = s.agreement_id JOIN dev_collaborator c ON c.id = a.collaborator_id WHERE c.tax_id = 'TEST-B0001';
--   DELETE a FROM dev_sales_agreement a JOIN dev_collaborator c ON c.id = a.collaborator_id WHERE c.tax_id = 'TEST-B0001';
--   DELETE FROM dev_document WHERE name = 'test-contract-TEST-B0001.pdf';
--   DELETE FROM dev_collaborator WHERE tax_id = 'TEST-B0001';
--   DELETE FROM dev_customer WHERE tax_id = 'TEST-C0001';
--   DELETE d FROM dev_driver d JOIN dev_app_user u ON u.id = d.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE r FROM dev_user_role r JOIN dev_app_user u ON u.id = r.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE FROM dev_app_user WHERE FIND_IN_SET(email, @accounts);
--
-- Rows that other records point to since then (orders, routes, audit log)
-- stop the deletes: those accounts are no longer only test data.
-- =====================================================================

-- USE your_database;

SET NAMES utf8mb4 COLLATE utf8mb4_unicode_ci;

DROP TEMPORARY TABLE IF EXISTS test_account;
CREATE TEMPORARY TABLE test_account (
  email VARCHAR(150) NOT NULL PRIMARY KEY,
  name VARCHAR(80) NOT NULL,
  type VARCHAR(20) NOT NULL,
  department VARCHAR(80) NULL,
  role VARCHAR(60) NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
INSERT INTO test_account VALUES
  ('demo.gestion@amason.com', 'Gestión', 'employee', 'Administración', 'Administrativo'),
  ('demo.logistica@amason.com', 'Logística', 'employee', 'Logística', 'Gestor de logística'),
  ('demo.repartidor@amason.com', 'Repartidor', 'employee', 'Logística', 'Repartidor'),
  ('demo.punto@amason.com', 'Punto de recogida', 'employee', NULL, NULL),
  ('demo.vendedor@amason.test', 'Vendedor', 'collaborator', NULL, NULL),
  ('demo.cliente@amason.test', 'Cliente', 'customer', NULL, NULL);

-- 1. Check. The name of the constraint in the error says what is missing.
DROP TEMPORARY TABLE IF EXISTS test_account_precheck;
CREATE TEMPORARY TABLE test_account_precheck (
  administrators INT NOT NULL,
  password_sources INT NOT NULL,
  missing_departments INT NOT NULL,
  missing_roles INT NOT NULL,
  pickup_points INT NOT NULL,
  emails_of_other_accounts INT NOT NULL,
  CONSTRAINT test_account_precheck_administrator_missing CHECK (administrators > 0),
  CONSTRAINT test_account_precheck_logistica_account_missing CHECK (password_sources = 1),
  CONSTRAINT test_account_precheck_department_missing CHECK (missing_departments = 0),
  CONSTRAINT test_account_precheck_role_missing CHECK (missing_roles = 0),
  CONSTRAINT test_account_precheck_pickup_point_missing_or_taken CHECK (pickup_points = 1),
  CONSTRAINT test_account_precheck_email_used_by_another_kind_of_account CHECK (emails_of_other_accounts = 0)
);
INSERT INTO test_account_precheck SELECT
  (SELECT COUNT(*) FROM dev_app_user WHERE type = 'admin' AND active = 1),
  (SELECT COUNT(*) FROM dev_app_user WHERE email = 'logistica@amason.com'),
  (SELECT COUNT(*) FROM test_account t WHERE t.department IS NOT NULL
    AND (SELECT COUNT(*) FROM dev_department d WHERE d.name = t.department) <> 1),
  (SELECT COUNT(*) FROM test_account t WHERE t.role IS NOT NULL
    AND (SELECT COUNT(*) FROM dev_role r JOIN dev_department d ON d.id = r.department_id
         WHERE r.name = t.role AND d.name = t.department) <> 1),
  (SELECT COUNT(*) FROM dev_pickup_point p
    LEFT JOIN dev_app_user u ON u.id = p.user_id
    WHERE p.name = 'Punto amasOn Centro' AND p.type = 'own' AND p.collaborator_id IS NULL
      AND (p.user_id IS NULL OR u.email = 'demo.punto@amason.com')),
  (SELECT COUNT(*) FROM dev_app_user u JOIN test_account t ON t.email = u.email
    WHERE CAST(u.type AS CHAR) <> t.type);
DROP TEMPORARY TABLE test_account_precheck;

START TRANSACTION;

SET @admin = (SELECT MIN(id) FROM dev_app_user WHERE type = 'admin' AND active = 1);
SET @password_hash = (SELECT password_hash FROM dev_app_user WHERE email = 'logistica@amason.com');

-- 2. The accounts. A second run activates and unlocks them, and keeps their
--    password.
INSERT INTO dev_app_user (email, password_hash, name, last_name, type, department_id)
SELECT t.email, @password_hash, t.name, 'Demo', t.type,
  (SELECT d.id FROM dev_department d WHERE d.name = t.department)
FROM test_account t
ON DUPLICATE KEY UPDATE name = VALUES(name), last_name = VALUES(last_name),
  department_id = VALUES(department_id), active = 1, failed_attempts = 0, locked_until = NULL;

INSERT IGNORE INTO dev_user_role (user_id, role_id, assigned_by)
SELECT u.id, r.id, @admin
FROM test_account t
JOIN dev_app_user u ON u.email = t.email
JOIN dev_department d ON d.name = t.department
JOIN dev_role r ON r.name = t.role AND r.department_id = d.id;

-- 3. What each view needs besides the account.
SET @driver_user = (SELECT id FROM dev_app_user WHERE email = 'demo.repartidor@amason.com');
INSERT INTO dev_driver (user_id, available)
SELECT @driver_user, 1 FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_driver WHERE user_id = @driver_user);

SET @point_user = (SELECT id FROM dev_app_user WHERE email = 'demo.punto@amason.com');
UPDATE dev_pickup_point SET user_id = @point_user, row_version = row_version + 1
WHERE name = 'Punto amasOn Centro' AND type = 'own' AND collaborator_id IS NULL
  AND user_id IS NULL;

INSERT INTO dev_customer (type, tax_id, name, email, user_id)
SELECT 'individual', 'TEST-C0001', 'Cliente Demo', u.email, u.id
FROM dev_app_user u WHERE u.email = 'demo.cliente@amason.test'
ON DUPLICATE KEY UPDATE user_id = VALUES(user_id), active = 1;

INSERT INTO dev_collaborator (type, tax_id, legal_name, trade_name, email, user_id)
SELECT 'company', 'TEST-B0001', 'Vendedor Demo S.L.', 'Vendedor Demo', u.email, u.id
FROM dev_app_user u WHERE u.email = 'demo.vendedor@amason.test'
ON DUPLICATE KEY UPDATE user_id = VALUES(user_id), active = 1;
SET @seller = (SELECT id FROM dev_collaborator WHERE tax_id = 'TEST-B0001');

-- A seller needs an agreement in force: the contract (a document record in a
-- folder), an accepted negotiation step and the agreement itself.
INSERT INTO dev_folder (name, parent_folder_id, department_id, customer_id, owner_id)
SELECT 'Test contracts', NULL, NULL, NULL, @admin FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_folder WHERE name = 'Test contracts' AND parent_folder_id IS NULL);
SET @contracts_folder = (SELECT id FROM dev_folder WHERE name = 'Test contracts' AND parent_folder_id IS NULL);

INSERT INTO dev_document (folder_id, name, file_path, mime_type, size_bytes, owner_id)
SELECT @contracts_folder, 'test-contract-TEST-B0001.pdf', 'test/contracts/TEST-B0001.pdf',
  'application/pdf', 1024, @admin FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_document
                  WHERE folder_id = @contracts_folder AND name = 'test-contract-TEST-B0001.pdf');
SET @contract = (SELECT id FROM dev_document
                 WHERE folder_id = @contracts_folder AND name = 'test-contract-TEST-B0001.pdf');

-- An agreement is born in negotiation; a second run does not add another one.
INSERT INTO dev_sales_agreement (collaborator_id, status)
SELECT @seller, 'negotiating' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_sales_agreement WHERE collaborator_id = @seller);
SET @agreement = (SELECT MAX(id) FROM dev_sales_agreement WHERE collaborator_id = @seller);

INSERT INTO dev_sales_negotiation_step
  (agreement_id, sequence, proposed_by, commission_pct, payout_day, start_date, comment, recorded_by)
SELECT @agreement, 1, 'amason', 10.00, 5, UTC_DATE(), 'Test terms', @admin FROM DUAL
WHERE (SELECT status FROM dev_sales_agreement WHERE id = @agreement) = 'negotiating'
  AND NOT EXISTS (SELECT 1 FROM dev_sales_negotiation_step WHERE agreement_id = @agreement);

UPDATE dev_sales_agreement
SET status = 'agreed', accepted_sequence = 1, contract_document_id = @contract, negotiated_by = @admin
WHERE id = @agreement AND status = 'negotiating';

COMMIT;

-- 4. Result: one row per account, with the view it opens. Every column after
--    the type must be 1.
SELECT t.email, CAST(u.type AS CHAR) AS type,
  u.active,
  (t.role IS NULL OR EXISTS (SELECT 1 FROM dev_user_role ur JOIN dev_role r ON r.id = ur.role_id
     WHERE ur.user_id = u.id AND r.name = t.role)) AS has_role,
  CASE t.email
    WHEN 'demo.repartidor@amason.com' THEN EXISTS (SELECT 1 FROM dev_driver WHERE user_id = u.id)
    WHEN 'demo.punto@amason.com' THEN EXISTS (SELECT 1 FROM dev_pickup_point WHERE user_id = u.id AND active = 1)
    WHEN 'demo.cliente@amason.test' THEN EXISTS (SELECT 1 FROM dev_customer WHERE user_id = u.id AND active = 1)
    WHEN 'demo.vendedor@amason.test' THEN EXISTS (SELECT 1 FROM dev_v_collaborator WHERE user_id = u.id AND is_seller <> 0)
    ELSE 1 END AS view_ready
FROM test_account t
JOIN dev_app_user u ON u.email = t.email
ORDER BY t.email;

DROP TEMPORARY TABLE test_account;
