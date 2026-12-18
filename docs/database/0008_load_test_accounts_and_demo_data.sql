-- =====================================================================
-- amasOn: test accounts for each area of the web, and the demo data they
-- work on (#287, #264)
--
-- Why this script changed: issue #287 was misunderstood. The first version
-- of 0008 (PR #352) created one database user per service, but what #287
-- needed was a test account of the web for each area, so that every view can
-- be opened and checked. That first version was not lost: it moved to
-- 0011_add_service_database_users.sql with the same grants, and the table
-- ownership check of CI still reads it. The demo data of 0009_load_demo_data
-- (#264) is now loaded here too, so that each account opens a view with
-- something in it: one script, run once, leaves the demo ready.
--
-- THIS SCRIPT LOADS TEST DATA. Everything in it is invented: names, tax IDs,
-- addresses, plates and e-mails are not real, and the addresses and
-- coordinates are only streets and squares of Madrid.
--
-- The accounts, and what each one sees after logging in:
--
--   demo.gestion@amason.com     employee of Administración, role Administrativo  -> /app
--   demo.logistica@amason.com   employee of Logística, role Gestor de logística  -> /app/shipments
--   demo.repartidor@amason.com  employee of Logística, role Repartidor, driver   -> /driver
--                               with licence B and the route of today (van DEMO-V01, 3 deliveries
--                               and 1 stop at amaSón Demo Central)
--   demo.punto@amason.com       employee, account of "amaSón Demo Central"       -> /pickup-point
--                               (one parcel waiting to be collected, one more coming in today's route)
--   demo.vendedor@amason.test   account of the seller "Tienda Demo Norte"        -> /seller
--                               (DEMO-B0001: agreement in force, 4 products, lines in 2 orders)
--   demo.cliente@amason.test    account of the customer "Clara Demo Cliente"     -> /account
--                               (DEMO-C0001: 1 order and 3 shipments)
--
-- No password is written here: every account starts with the password of
-- logistica@amason.com, whose hash is copied. A second run keeps the password
-- each account has by then.
--
-- The demo data, with the `dev_` prefix:
--
--   - 6 sellers with an agreement in force, and 24 of their products in 6
--     categories (with the 6 categories and the featured products of the
--     store), in Spanish and, if 0005 was run, in English.
--   - 3 suppliers and 6 products of amasOn itself, bought from them.
--   - 8 vehicles (2 motorbikes, 4 vans, 2 trucks) in several states.
--   - 5 pickup points (2 own, 3 outside ones) with their opening hours.
--   - 6 customers, 6 orders with their lines (what is owed to the sellers),
--     and 14 shipments in every status, with their history.
--   - The route of TODAY for demo.repartidor: one van, three deliveries and
--     one stop at amaSón Demo Central, with their parcels in `assigned`.
--
-- It needs, and checks before changing anything (the name of the constraint
-- in the error says what is missing): an active administrator (the author of
-- the folder, the contracts, the agreements and the approvals), the account
-- logistica@amason.com, the departments Administración and Logística, the
-- roles Administrativo, Gestor de logística and Repartidor in them, and that
-- the accounts, DEMO-B0001, DEMO-C0001 and amaSón Demo Central are not linked
-- to anything else. Run it after 0001 to 0007.
--
-- Why it is safe to run again: every row is found by its natural key (email,
-- tax ID, plate, reference, tracking code, order number), so a second run
-- updates what the first one loaded and adds nothing twice. It also puts the
-- demo back in its starting point: it activates and unlocks the accounts,
-- makes the driver available, restores a suspended agreement, and deletes
-- and creates again the routes of the demo vehicles and the history of the
-- demo parcels, dated today (day of Europe/Madrid). Run it the evening
-- before the demo, or the morning of it, to have a route dated that day.
--
-- It does not change the schema and it never touches a row that does not
-- belong to the demo. What already exists (vehicle types, rates, categories,
-- featured products) is left as it is: only what is missing is created. It
-- uses the `dev_` tables: the demo is not loaded in production.
--
-- Run it with "stop on error" on and with the connection in utf8mb4 (the
-- names have accents). It is one transaction: if it stops before the end,
-- close the connection and nothing is changed.
--
--   mariadb --default-character-set=utf8mb4 ... < 0008_load_test_accounts_and_demo_data.sql
--
-- The contracts of the sellers are records of documents without a file.
--
-- Rollback: make a backup first. The accounts can be removed; the demo data
-- is removed only by hand, on purpose (deleting sellers and agreements must
-- be a conscious decision). To remove the accounts, the demo rows go back to
-- having no account and the route of today goes with the driver:
--
--   SET @accounts = 'demo.gestion@amason.com,demo.logistica@amason.com,demo.repartidor@amason.com,demo.punto@amason.com,demo.vendedor@amason.test,demo.cliente@amason.test';
--   UPDATE dev_pickup_point SET user_id = NULL WHERE user_id IN (SELECT id FROM dev_app_user WHERE FIND_IN_SET(email, @accounts));
--   UPDATE dev_collaborator SET user_id = NULL WHERE user_id IN (SELECT id FROM dev_app_user WHERE FIND_IN_SET(email, @accounts));
--   UPDATE dev_customer SET user_id = NULL WHERE user_id IN (SELECT id FROM dev_app_user WHERE FIND_IN_SET(email, @accounts));
--   DELETE s FROM dev_route_stop s JOIN dev_route r ON r.id = s.route_id JOIN dev_vehicle_assignment a ON a.id = r.assignment_id JOIN dev_driver d ON d.id = a.driver_id JOIN dev_app_user u ON u.id = d.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE r FROM dev_route r JOIN dev_vehicle_assignment a ON a.id = r.assignment_id JOIN dev_driver d ON d.id = a.driver_id JOIN dev_app_user u ON u.id = d.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE a FROM dev_vehicle_assignment a JOIN dev_driver d ON d.id = a.driver_id JOIN dev_app_user u ON u.id = d.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE d FROM dev_driver d JOIN dev_app_user u ON u.id = d.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE r FROM dev_user_role r JOIN dev_app_user u ON u.id = r.user_id WHERE FIND_IN_SET(u.email, @accounts);
--   DELETE FROM dev_app_user WHERE FIND_IN_SET(email, @accounts);
--
-- Rows that other records point to since then (orders placed from the web,
-- deliveries, audit log) stop the deletes: those accounts are no longer only
-- test data. The demo rows are the ones with a tax ID that starts with
-- `DEMO`, a reference that contains `-DEMO-`, a plate that starts with
-- `DEMO-`, a tracking code that starts with `AMDEMO` and an order number that
-- starts with `DEMO-`.
-- =====================================================================

-- USE your_database;

SET NAMES utf8mb4 COLLATE utf8mb4_unicode_ci;

-- Today in Madrid, as the API computes it. If the server has no time zone
-- tables, CONVERT_TZ gives NULL and we add one hour (winter time), which is
-- when the demo is.
SET @today = DATE(IFNULL(
  CONVERT_TZ(UTC_TIMESTAMP(), '+00:00', 'Europe/Madrid'),
  UTC_TIMESTAMP() + INTERVAL 1 HOUR));

-- The accounts, and the demo row that each one is linked to (`link_kind`
-- says in which table).
DROP TEMPORARY TABLE IF EXISTS test_account;
CREATE TEMPORARY TABLE test_account (
  email VARCHAR(150) NOT NULL PRIMARY KEY,
  name VARCHAR(80) NOT NULL,
  type VARCHAR(20) NOT NULL,
  department VARCHAR(80) NULL,
  role VARCHAR(60) NULL,
  link_kind VARCHAR(20) NULL,
  link_key VARCHAR(150) NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
INSERT INTO test_account VALUES
  ('demo.gestion@amason.com', 'Gestión', 'employee', 'Administración', 'Administrativo', NULL, NULL),
  ('demo.logistica@amason.com', 'Logística', 'employee', 'Logística', 'Gestor de logística', NULL, NULL),
  ('demo.repartidor@amason.com', 'Repartidor', 'employee', 'Logística', 'Repartidor', NULL, NULL),
  ('demo.punto@amason.com', 'Punto de recogida', 'employee', NULL, NULL, 'pickup_point', 'amaSón Demo Central'),
  ('demo.vendedor@amason.test', 'Vendedor', 'collaborator', NULL, NULL, 'collaborator', 'DEMO-B0001'),
  ('demo.cliente@amason.test', 'Cliente', 'customer', NULL, NULL, 'customer', 'DEMO-C0001');

-- 1. Check. The name of the constraint in the error says what is missing.
--    `links_taken` counts the demo rows linked to another account, and the
--    accounts linked to another row: the script would have to move a link
--    that someone made on purpose.
DROP TEMPORARY TABLE IF EXISTS test_account_precheck;
CREATE TEMPORARY TABLE test_account_precheck (
  administrators INT NOT NULL,
  password_sources INT NOT NULL,
  missing_departments INT NOT NULL,
  missing_roles INT NOT NULL,
  wrong_pickup_points INT NOT NULL,
  links_taken INT NOT NULL,
  emails_of_other_accounts INT NOT NULL,
  CONSTRAINT test_account_precheck_administrator_missing CHECK (administrators > 0),
  CONSTRAINT test_account_precheck_logistica_account_missing CHECK (password_sources = 1),
  CONSTRAINT test_account_precheck_department_missing CHECK (missing_departments = 0),
  CONSTRAINT test_account_precheck_role_missing CHECK (missing_roles = 0),
  CONSTRAINT test_account_precheck_demo_pickup_point_not_own CHECK (wrong_pickup_points = 0),
  CONSTRAINT test_account_precheck_link_taken_by_another_account CHECK (links_taken = 0),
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
  -- The point of demo.punto is created below as an own point; one with that
  -- name that is not own cannot be given to an employee.
  (SELECT COUNT(*) FROM dev_pickup_point
    WHERE name = 'amaSón Demo Central' AND (type <> 'own' OR collaborator_id IS NOT NULL)),
  (SELECT COUNT(*) FROM dev_pickup_point p JOIN test_account t ON t.link_kind = 'pickup_point'
     LEFT JOIN dev_app_user u ON u.id = p.user_id
     WHERE (p.name = t.link_key AND p.user_id IS NOT NULL AND u.email <> t.email)
        OR (p.name <> t.link_key AND u.email = t.email))
  + (SELECT COUNT(*) FROM dev_collaborator c JOIN test_account t ON t.link_kind = 'collaborator'
     LEFT JOIN dev_app_user u ON u.id = c.user_id
     WHERE (c.tax_id = t.link_key AND c.user_id IS NOT NULL AND u.email <> t.email)
        OR (c.tax_id <> t.link_key AND u.email = t.email))
  + (SELECT COUNT(*) FROM dev_customer c JOIN test_account t ON t.link_kind = 'customer'
     LEFT JOIN dev_app_user u ON u.id = c.user_id
     WHERE (c.tax_id = t.link_key AND c.user_id IS NOT NULL AND u.email <> t.email)
        OR (c.tax_id <> t.link_key AND u.email = t.email)),
  (SELECT COUNT(*) FROM dev_app_user u JOIN test_account t ON t.email = u.email
    WHERE CAST(u.type AS CHAR) <> t.type);
DROP TEMPORARY TABLE test_account_precheck;

START TRANSACTION;

SET @admin = (SELECT MIN(id) FROM dev_app_user WHERE type = 'admin' AND active = 1);
SET @password_hash = (SELECT password_hash FROM dev_app_user WHERE email = 'logistica@amason.com');

-- ---------------------------------------------------------------------
-- 2. The accounts. A second run activates and unlocks them, and keeps their
--    password. They are linked to the demo rows at the end, once those exist.
-- ---------------------------------------------------------------------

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

-- The driver, available, with the licence of a van (the route of today is in
-- one).
SET @driver_user = (SELECT id FROM dev_app_user WHERE email = 'demo.repartidor@amason.com');
INSERT INTO dev_driver (user_id, available)
SELECT @driver_user, 1 FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_driver WHERE user_id = @driver_user);
UPDATE dev_driver SET available = 1, unavailable_reason = NULL
WHERE user_id = @driver_user AND available = 0;
SET @driver = (SELECT id FROM dev_driver WHERE user_id = @driver_user);
INSERT IGNORE INTO dev_driver_license (driver_id, license) VALUES (@driver, 'B');

-- ---------------------------------------------------------------------
-- Customers (DEMO-C0001 gets the account demo.cliente at the end)
-- ---------------------------------------------------------------------

INSERT INTO dev_customer (type, tax_id, name, email, phone, address, postal_code, city, latitude, longitude)
VALUES
  ('individual', 'DEMO-C0001', 'Clara Demo Cliente', 'clara@cliente.amason.test', '600000011', 'Calle de Alcalá 100', '28009', 'Madrid', 40.423400, -3.678000),
  ('company', 'DEMO-C0002', 'Distribuciones Demo S.L.', 'compras@distribuciones-demo.amason.test', '910000002', 'Calle de Serrano 50', '28001', 'Madrid', 40.430500, -3.687900),
  ('individual', 'DEMO-C0003', 'Mario Demo Comprador', 'mario@cliente.amason.test', '600000013', 'Calle de Toledo 45', '28005', 'Madrid', 40.411900, -3.710200),
  ('company', 'DEMO-C0004', 'Librería Demo Atocha S.L.', 'pedidos@libreria-atocha.amason.test', '910000004', 'Paseo del Prado 12', '28014', 'Madrid', 40.413000, -3.692400),
  ('individual', 'DEMO-C0005', 'Elena Demo Cliente', 'elena@cliente.amason.test', '600000015', 'Calle de Bravo Murillo 150', '28020', 'Madrid', 40.449000, -3.702700),
  ('company', 'DEMO-C0006', 'Estudio Demo Creativo S.L.', 'hola@estudio-demo.amason.test', '910000006', 'Calle de Hortaleza 75', '28004', 'Madrid', 40.425600, -3.697800)
ON DUPLICATE KEY UPDATE name = VALUES(name), active = 1;

-- ---------------------------------------------------------------------
-- Collaborators: 6 sellers and 3 owners of outside pickup points
-- (DEMO-B0001 gets the account demo.vendedor at the end)
-- ---------------------------------------------------------------------

INSERT INTO dev_collaborator (type, tax_id, legal_name, trade_name, email, phone, address, postal_code, city, iban)
VALUES
  ('company', 'DEMO-B0001', 'Tienda Demo Norte S.L.', 'Tienda Demo Norte', 'ventas@tienda-norte.amason.test', '910000011', 'Calle de Bravo Murillo 20', '28015', 'Madrid', 'ES0000000000000000000001'),
  ('individual', 'DEMO-B0002', 'Sofía Demo Artesana', 'Artesanía Demo Sur', 'hola@artesania-sur.amason.test', '910000012', 'Calle de Embajadores 40', '28012', 'Madrid', 'ES0000000000000000000002'),
  ('company', 'DEMO-B0003', 'Moda Demo Este S.L.', 'Ropa Demo Este', 'info@ropa-este.amason.test', '910000013', 'Calle de O''Donnell 30', '28009', 'Madrid', 'ES0000000000000000000003'),
  ('company', 'DEMO-B0004', 'Deportes Demo Oeste S.L.', 'Deportes Demo Oeste', 'info@deportes-oeste.amason.test', '910000016', 'Calle de Princesa 55', '28008', 'Madrid', 'ES0000000000000000000004'),
  ('individual', 'DEMO-B0005', 'Lucas Demo Librero', 'Libros Demo Centro', 'lucas@libros-centro.amason.test', '910000017', 'Calle de las Huertas 18', '28014', 'Madrid', 'ES0000000000000000000005'),
  ('company', 'DEMO-B0006', 'Despensa Demo Gourmet S.L.', 'Despensa Demo Gourmet', 'pedidos@despensa-gourmet.amason.test', '910000018', 'Calle de Velázquez 90', '28006', 'Madrid', 'ES0000000000000000000006'),
  ('company', 'DEMO-B0007', 'Papelería Demo Centro S.L.', 'Papelería Demo Centro', 'info@papeleria-centro.amason.test', '910000014', 'Calle de Fuencarral 70', '28004', 'Madrid', NULL),
  ('individual', 'DEMO-B0008', 'Pablo Demo Quiosco', 'Kiosco Demo Plaza', 'pablo@kiosco-plaza.amason.test', '910000015', 'Plaza de Santa Ana 3', '28012', 'Madrid', NULL),
  ('company', 'DEMO-B0009', 'Copistería Demo Retiro S.L.', 'Copistería Demo Retiro', 'info@copisteria-retiro.amason.test', '910000019', 'Calle de Alcalá 250', '28028', 'Madrid', NULL)
ON DUPLICATE KEY UPDATE legal_name = VALUES(legal_name), active = 1;

-- A seller needs an agreement in force: the contract (a document record in a
-- folder), an accepted negotiation step and the agreement itself. Their
-- author columns cannot be empty, so without an administrator none of this is
-- loaded (and with it, no product or order of a seller).
INSERT INTO dev_folder (name, parent_folder_id, department_id, customer_id, owner_id)
SELECT 'Demo contracts', NULL, NULL, NULL, @admin FROM DUAL
WHERE @admin IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM dev_folder WHERE name = 'Demo contracts' AND parent_folder_id IS NULL);
SET @contracts_folder = (SELECT id FROM dev_folder WHERE name = 'Demo contracts' AND parent_folder_id IS NULL);

DROP TEMPORARY TABLE IF EXISTS demo_terms;
CREATE TEMPORARY TABLE demo_terms (
  tax_id VARCHAR(15) NOT NULL PRIMARY KEY,
  commission_pct DECIMAL(5,2) NOT NULL,
  payout_day TINYINT NOT NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
INSERT INTO demo_terms VALUES
  ('DEMO-B0001', 12.00, 5),
  ('DEMO-B0002', 10.00, 10),
  ('DEMO-B0003', 15.00, 5),
  ('DEMO-B0004', 11.00, 15),
  ('DEMO-B0005', 8.00, 1),
  ('DEMO-B0006', 13.00, 20);

INSERT INTO dev_document (folder_id, name, file_path, mime_type, size_bytes, owner_id)
SELECT @contracts_folder, CONCAT('demo-contract-', c.tax_id, '.pdf'),
  CONCAT('demo/contracts/', c.tax_id, '.pdf'), 'application/pdf', 1024, @admin
FROM demo_terms t
JOIN dev_collaborator c ON c.tax_id = t.tax_id
WHERE @admin IS NOT NULL AND @contracts_folder IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM dev_document d
                  WHERE d.folder_id = @contracts_folder AND d.name = CONCAT('demo-contract-', c.tax_id, '.pdf'));

-- An agreement is born in negotiation; a second run does not add another one.
INSERT INTO dev_sales_agreement (collaborator_id, status)
SELECT c.id, 'negotiating' FROM demo_terms t
JOIN dev_collaborator c ON c.tax_id = t.tax_id
WHERE @admin IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM dev_sales_agreement a WHERE a.collaborator_id = c.id);

INSERT INTO dev_sales_negotiation_step
  (agreement_id, sequence, proposed_by, commission_pct, payout_day, start_date, comment, recorded_by)
SELECT a.id, 1, 'amason', t.commission_pct, t.payout_day, @today - INTERVAL 30 DAY, 'Demo terms', @admin
FROM demo_terms t
JOIN dev_collaborator c ON c.tax_id = t.tax_id
JOIN dev_sales_agreement a ON a.collaborator_id = c.id
WHERE @admin IS NOT NULL AND a.status = 'negotiating'
  AND NOT EXISTS (SELECT 1 FROM dev_sales_negotiation_step s WHERE s.agreement_id = a.id);

UPDATE dev_sales_agreement a
JOIN dev_collaborator c ON c.id = a.collaborator_id
JOIN demo_terms t ON t.tax_id = c.tax_id
JOIN dev_document d ON d.folder_id = @contracts_folder AND d.name = CONCAT('demo-contract-', c.tax_id, '.pdf')
SET a.status = 'agreed', a.accepted_sequence = 1, a.contract_document_id = d.id, a.negotiated_by = @admin
WHERE @admin IS NOT NULL AND a.status = 'negotiating';

-- Back to the starting point: a seller that was suspended in a rehearsal.
UPDATE dev_sales_agreement a
JOIN dev_collaborator c ON c.id = a.collaborator_id
JOIN demo_terms t ON t.tax_id = c.tax_id
SET a.status = 'agreed', a.status_reason = NULL
WHERE a.status = 'suspended';

DROP TEMPORARY TABLE demo_terms;

-- Outside pickup points are approved by logistics (a reviewer is needed).
INSERT INTO dev_logistics_application (collaborator_id, service, status, reviewed_by, reviewed_at)
SELECT c.id, 'pickup_point', 'approved', @admin, UTC_TIMESTAMP()
FROM dev_collaborator c
WHERE c.tax_id IN ('DEMO-B0007', 'DEMO-B0008', 'DEMO-B0009') AND @admin IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM dev_logistics_application a
                  WHERE a.collaborator_id = c.id AND a.service = 'pickup_point' AND a.status IN ('pending', 'approved'));

-- ---------------------------------------------------------------------
-- Suppliers (of the products of amasOn itself)
-- ---------------------------------------------------------------------

INSERT INTO dev_supplier (tax_id, name, email, phone, address)
VALUES
  ('DEMO-S0001', 'Embalajes Demo Norte S.L.', 'pedidos@embalajes-norte.amason.test', '910000031', 'Polígono Demo, nave 4, Alcobendas'),
  ('DEMO-S0002', 'Papel y Cartón Demo S.A.', 'ventas@papel-carton.amason.test', '910000032', 'Calle de la Industria 12, Getafe'),
  ('DEMO-S0003', 'Suministros Demo Logística S.L.', 'info@suministros-demo.amason.test', '910000033', 'Avenida de la Logística 8, Coslada')
ON DUPLICATE KEY UPDATE name = VALUES(name), active = 1;

-- ---------------------------------------------------------------------
-- Products (24 of sellers in 6 categories, 6 of amasOn from its suppliers)
-- ---------------------------------------------------------------------

-- The reference starts with the code of its category (`TEC-DEMO-01` is in
-- `TEC`), which is how the store groups them.
DROP TEMPORARY TABLE IF EXISTS demo_product;
CREATE TEMPORARY TABLE demo_product (
  reference VARCHAR(40) NOT NULL PRIMARY KEY,
  seller_tax_id VARCHAR(15) NULL,
  supplier_tax_id VARCHAR(15) NULL,
  name_es VARCHAR(150) NOT NULL,
  description_es TEXT NOT NULL,
  name_en VARCHAR(150) NOT NULL,
  description_en TEXT NOT NULL,
  price_cents INT NOT NULL,
  weight_g INT NOT NULL,
  stock INT NOT NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

INSERT INTO demo_product VALUES
  ('TEC-DEMO-01', 'DEMO-B0001', NULL, 'Ratón inalámbrico', 'Ratón ergonómico de 2,4 GHz con receptor USB y pilas incluidas.', 'Wireless mouse', 'Ergonomic 2.4 GHz mouse with USB receiver and batteries included.', 1599, 90, 40),
  ('TEC-DEMO-02', 'DEMO-B0001', NULL, 'Teclado compacto', 'Teclado compacto con teclas silenciosas y conexión Bluetooth.', 'Compact keyboard', 'Compact keyboard with quiet keys and Bluetooth connection.', 2999, 450, 25),
  ('TEC-DEMO-03', 'DEMO-B0001', NULL, 'Soporte para portátil', 'Soporte de aluminio plegable y regulable en altura.', 'Laptop stand', 'Foldable aluminium stand with adjustable height.', 2450, 700, 18),
  ('TEC-DEMO-04', 'DEMO-B0001', NULL, 'Auriculares Bluetooth', 'Auriculares de diadema con cancelación de ruido y 30 horas de batería.', 'Bluetooth headphones', 'Over-ear headphones with noise cancelling and 30 hours of battery.', 5990, 280, 22),
  ('HOG-DEMO-01', 'DEMO-B0002', NULL, 'Taza de cerámica artesanal', 'Taza de 350 ml hecha y esmaltada a mano.', 'Handmade ceramic mug', 'Handmade, hand-glazed 350 ml mug.', 1250, 380, 60),
  ('HOG-DEMO-02', 'DEMO-B0002', NULL, 'Cuenco de barro', 'Cuenco de barro cocido para servir, apto para el horno.', 'Clay bowl', 'Fired clay serving bowl, oven safe.', 1890, 620, 30),
  ('HOG-DEMO-03', 'DEMO-B0002', NULL, 'Jarrón pintado a mano', 'Jarrón de 25 cm con decoración pintada a mano.', 'Hand-painted vase', '25 cm vase with hand-painted decoration.', 3450, 900, 12),
  ('HOG-DEMO-04', 'DEMO-B0002', NULL, 'Vela aromática de soja', 'Vela de cera de soja con aroma a lavanda, 40 horas de duración.', 'Soy scented candle', 'Soy wax candle with lavender scent, 40 hours of burn time.', 1490, 300, 45),
  ('MOD-DEMO-01', 'DEMO-B0003', NULL, 'Camiseta de algodón', 'Camiseta unisex de algodón orgánico.', 'Cotton T-shirt', 'Unisex organic cotton T-shirt.', 1500, 180, 80),
  ('MOD-DEMO-02', 'DEMO-B0003', NULL, 'Sudadera con capucha', 'Sudadera con capucha y bolsillo canguro, tejido de felpa.', 'Hooded sweatshirt', 'Hooded sweatshirt with kangaroo pocket, fleece fabric.', 3490, 650, 35),
  ('MOD-DEMO-03', 'DEMO-B0003', NULL, 'Gorra bordada', 'Gorra de algodón con el logotipo bordado.', 'Embroidered cap', 'Cotton cap with embroidered logo.', 1290, 110, 50),
  ('MOD-DEMO-04', 'DEMO-B0003', NULL, 'Bufanda de lana', 'Bufanda de lana merino suave, 180 cm.', 'Wool scarf', 'Soft merino wool scarf, 180 cm.', 2290, 200, 28),
  ('DEP-DEMO-01', 'DEMO-B0004', NULL, 'Esterilla de yoga', 'Esterilla antideslizante de 6 mm con correa de transporte.', 'Yoga mat', 'Non-slip 6 mm mat with carrying strap.', 2490, 1100, 40),
  ('DEP-DEMO-02', 'DEMO-B0004', NULL, 'Botella térmica de acero', 'Botella de acero inoxidable de 750 ml, mantiene el frío 24 horas.', 'Steel thermal bottle', '750 ml stainless steel bottle, keeps cold for 24 hours.', 1990, 350, 70),
  ('DEP-DEMO-03', 'DEMO-B0004', NULL, 'Cuerda de saltar', 'Cuerda de saltar regulable con mangos de espuma.', 'Jump rope', 'Adjustable jump rope with foam handles.', 990, 150, 90),
  ('DEP-DEMO-04', 'DEMO-B0004', NULL, 'Mancuernas de neopreno (par)', 'Par de mancuernas de 3 kg recubiertas de neopreno.', 'Neoprene dumbbells (pair)', 'Pair of 3 kg neoprene-coated dumbbells.', 2790, 6200, 15),
  ('LIB-DEMO-01', 'DEMO-B0005', NULL, 'Cuaderno de tapa dura', 'Cuaderno A5 de 200 páginas con hojas punteadas.', 'Hardcover notebook', 'A5 notebook with 200 dotted pages.', 1190, 320, 100),
  ('LIB-DEMO-02', 'DEMO-B0005', NULL, 'Set de bolígrafos de gel', 'Set de 12 bolígrafos de gel de colores.', 'Gel pen set', 'Set of 12 coloured gel pens.', 890, 140, 120),
  ('LIB-DEMO-03', 'DEMO-B0005', NULL, 'Agenda 2027', 'Agenda semanal 2027 con tapa de cuero sintético.', '2027 planner', '2027 weekly planner with synthetic leather cover.', 1590, 380, 60),
  ('LIB-DEMO-04', 'DEMO-B0005', NULL, 'Novela: La ciudad de los tejados', 'Novela de misterio ambientada en Madrid, 320 páginas.', 'Novel: The City of Rooftops', 'Mystery novel set in Madrid, 320 pages.', 1790, 420, 35),
  ('ALI-DEMO-01', 'DEMO-B0006', NULL, 'Aceite de oliva virgen extra', 'Botella de 500 ml de aceite de primera presión en frío.', 'Extra virgin olive oil', '500 ml bottle of cold-pressed oil.', 1350, 900, 55),
  ('ALI-DEMO-02', 'DEMO-B0006', NULL, 'Miel de romero', 'Tarro de 500 g de miel cruda de romero.', 'Rosemary honey', '500 g jar of raw rosemary honey.', 990, 750, 48),
  ('ALI-DEMO-03', 'DEMO-B0006', NULL, 'Caja de turrón artesano', 'Caja de 400 g con cuatro variedades de turrón.', 'Artisan nougat box', '400 g box with four kinds of nougat.', 1890, 500, 30),
  ('ALI-DEMO-04', 'DEMO-B0006', NULL, 'Café de especialidad molido', 'Bolsa de 250 g de café de origen único, tueste medio.', 'Specialty ground coffee', '250 g bag of single-origin coffee, medium roast.', 1290, 260, 65),
  ('EMB-DEMO-01', NULL, 'DEMO-S0001', 'Caja de embalaje M', 'Caja de cartón de doble pared, 40 x 30 x 25 cm.', 'Packing box M', 'Double-wall cardboard box, 40 x 30 x 25 cm.', 399, 350, 500),
  ('EMB-DEMO-02', NULL, 'DEMO-S0001', 'Caja de embalaje L', 'Caja de cartón de doble pared, 60 x 40 x 40 cm.', 'Packing box L', 'Double-wall cardboard box, 60 x 40 x 40 cm.', 599, 600, 350),
  ('EMB-DEMO-03', NULL, 'DEMO-S0003', 'Cinta adhesiva de embalaje', 'Rollo de 66 m de cinta adhesiva marrón.', 'Packing tape', '66 m roll of brown adhesive tape.', 249, 200, 300),
  ('EMB-DEMO-04', NULL, 'DEMO-S0002', 'Sobre acolchado', 'Sobre acolchado para envíos pequeños, 22 x 33 cm.', 'Padded envelope', 'Padded envelope for small parcels, 22 x 33 cm.', 129, 40, 800),
  ('EMB-DEMO-05', NULL, 'DEMO-S0003', 'Papel de burbujas (rollo)', 'Rollo de 10 m de papel de burbujas.', 'Bubble wrap (roll)', '10 m roll of bubble wrap.', 699, 500, 120),
  ('EMB-DEMO-06', NULL, 'DEMO-S0002', 'Etiquetas adhesivas (100)', 'Pack de 100 etiquetas adhesivas para envíos.', 'Shipping labels (100)', 'Pack of 100 adhesive shipping labels.', 349, 150, 260);

-- A product of a seller can exist only if the seller has an agreement in
-- force, which the trigger checks: those of a seller without it are skipped.
INSERT INTO dev_product
  (collaborator_id, supplier_id, reference, name, description, is_own, price_cents, vat_rate, weight_g, stock, min_stock)
SELECT c.id, s.id, p.reference, p.name_es, p.description_es, p.seller_tax_id IS NULL, p.price_cents, 21.00,
  p.weight_g, p.stock, 5
FROM demo_product p
LEFT JOIN dev_collaborator c ON c.tax_id = p.seller_tax_id
LEFT JOIN dev_supplier s ON s.tax_id = p.supplier_tax_id
WHERE p.seller_tax_id IS NULL
   OR EXISTS (SELECT 1 FROM dev_v_collaborator v WHERE v.tax_id = p.seller_tax_id AND v.is_seller = 1)
ON DUPLICATE KEY UPDATE name = VALUES(name), description = VALUES(description),
  price_cents = VALUES(price_cents), weight_g = VALUES(weight_g), stock = VALUES(stock),
  active = 1;

-- The translations exist only if 0005 was run, and a script cannot test for a
-- table, so the statement is prepared only when the table is there.
SET @translations = IF(
  EXISTS (SELECT 1 FROM information_schema.TABLES
          WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_product_translation'),
  'INSERT INTO dev_product_translation (product_id, language, name, description)
   SELECT pr.id, t.language, IF(t.language = ''es'', d.name_es, d.name_en),
          IF(t.language = ''es'', d.description_es, d.description_en)
   FROM demo_product d, (SELECT ''es'' AS language UNION ALL SELECT ''en'') t, dev_product pr
   WHERE pr.reference = d.reference
   ON DUPLICATE KEY UPDATE name = VALUES(name), description = VALUES(description)',
  'DO 0');
PREPARE load_translations FROM @translations;
EXECUTE load_translations;
DEALLOCATE PREPARE load_translations;

DROP TEMPORARY TABLE demo_product;

-- The categories and the featured products of the store live in `setting`
-- (see crates/api/src/store.rs). A category or a list that exists is left as it is.
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.category.101', 'TEC:Tecnología', 'Demo store category' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.category.101'
                  OR setting_value LIKE 'TEC:%');
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.category.102', 'HOG:Hogar y artesanía', 'Demo store category' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.category.102'
                  OR setting_value LIKE 'HOG:%');
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.category.103', 'MOD:Moda', 'Demo store category' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.category.103'
                  OR setting_value LIKE 'MOD:%');
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.category.104', 'DEP:Deporte', 'Demo store category' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.category.104'
                  OR setting_value LIKE 'DEP:%');
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.category.105', 'LIB:Libros y papelería', 'Demo store category' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.category.105'
                  OR setting_value LIKE 'LIB:%');
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.category.106', 'ALI:Alimentación', 'Demo store category' FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.category.106'
                  OR setting_value LIKE 'ALI:%');

-- The first product of each category, in the order of the categories.
INSERT INTO dev_setting (setting_key, setting_value, description)
SELECT 'store.featured_products', GROUP_CONCAT(id ORDER BY reference SEPARATOR ','), 'Demo featured products'
FROM dev_product
WHERE reference REGEXP '^(TEC|HOG|MOD|DEP|LIB|ALI)-DEMO-01$' AND collaborator_id IS NOT NULL
HAVING COUNT(*) > 0
   AND NOT EXISTS (SELECT 1 FROM dev_setting WHERE setting_key = 'store.featured_products');

-- ---------------------------------------------------------------------
-- Vehicles
-- ---------------------------------------------------------------------

INSERT INTO dev_vehicle_type (type, required_license)
VALUES ('motorbike', 'A'), ('van', 'B'), ('truck', 'C')
ON DUPLICATE KEY UPDATE type = dev_vehicle_type.type;

INSERT INTO dev_vehicle_model (make, model)
VALUES ('Ford', 'Transit'), ('Mercedes-Benz', 'Sprinter'), ('Renault', 'Master'), ('Honda', 'PCX 125'), ('Yamaha', 'NMAX 125'), ('Iveco', 'Daily'), ('MAN', 'TGL')
ON DUPLICATE KEY UPDATE make = dev_vehicle_model.make;

INSERT INTO dev_vehicle (plate_number, type, model_id, max_load_kg, max_volume_m3, mileage, status, inspection_date, next_service_date, notes)
VALUES
  ('DEMO-V01', 'van', (SELECT id FROM dev_vehicle_model WHERE make = 'Ford' AND model = 'Transit'), 1200.00, 11.00, 42000, 'active', @today + INTERVAL 200 DAY, @today + INTERVAL 90 DAY, 'Demo vehicle'),
  ('DEMO-V02', 'van', (SELECT id FROM dev_vehicle_model WHERE make = 'Mercedes-Benz' AND model = 'Sprinter'), 1000.00, 10.50, 61000, 'active', @today + INTERVAL 120 DAY, @today + INTERVAL 60 DAY, 'Demo vehicle'),
  ('DEMO-V03', 'van', (SELECT id FROM dev_vehicle_model WHERE make = 'Renault' AND model = 'Master'), 1100.00, 10.00, 35000, 'active', @today + INTERVAL 250 DAY, @today + INTERVAL 120 DAY, 'Demo vehicle'),
  ('DEMO-V04', 'van', (SELECT id FROM dev_vehicle_model WHERE make = 'Ford' AND model = 'Transit'), 1200.00, 11.00, 98000, 'in_workshop', @today + INTERVAL 40 DAY, @today + INTERVAL -5 DAY, 'Demo vehicle'),
  ('DEMO-M01', 'motorbike', (SELECT id FROM dev_vehicle_model WHERE make = 'Honda' AND model = 'PCX 125'), 20.00, 0.10, 8000, 'active', @today + INTERVAL 300 DAY, @today + INTERVAL 150 DAY, 'Demo vehicle'),
  ('DEMO-M02', 'motorbike', (SELECT id FROM dev_vehicle_model WHERE make = 'Yamaha' AND model = 'NMAX 125'), 20.00, 0.10, 15000, 'active', @today + INTERVAL 180 DAY, @today + INTERVAL 70 DAY, 'Demo vehicle'),
  ('DEMO-T01', 'truck', (SELECT id FROM dev_vehicle_model WHERE make = 'Iveco' AND model = 'Daily'), 3500.00, 20.00, 120000, 'active', @today + INTERVAL 80 DAY, @today + INTERVAL 30 DAY, 'Demo vehicle'),
  ('DEMO-T02', 'truck', (SELECT id FROM dev_vehicle_model WHERE make = 'MAN' AND model = 'TGL'), 6000.00, 32.00, 210000, 'broken_down', @today + INTERVAL -20 DAY, @today + INTERVAL -10 DAY, 'Demo vehicle')
ON DUPLICATE KEY UPDATE type = VALUES(type), model_id = VALUES(model_id), max_load_kg = VALUES(max_load_kg),
  max_volume_m3 = VALUES(max_volume_m3), status = VALUES(status);

-- ---------------------------------------------------------------------
-- Pickup points and their opening hours (amaSón Demo Central gets the
-- account demo.punto at the end)
-- ---------------------------------------------------------------------

-- An outside point needs its collaborator to be approved, which needs an
-- administrator: without one, only the two own points are loaded.
INSERT INTO dev_pickup_point
  (name, type, tax_id, phone, email, address, postal_code, city, latitude, longitude, capacity,
   commission_pct, collaborator_id, created_by)
SELECT v.name, v.type, v.tax_id, v.phone, v.email, v.address, v.postal_code, 'Madrid', v.latitude, v.longitude,
  v.capacity, v.commission_pct, c.id, @admin
FROM (
  SELECT 'amaSón Demo Central' AS name, 'own' AS type, 'DEMO-P0001' AS tax_id, '910000021' AS phone, 'central@amason.test' AS email, 'Calle de Goya 20' AS address, '28001' AS postal_code, 40.424700 AS latitude, -3.683500 AS longitude, 200 AS capacity, 0.00 AS commission_pct, NULL AS owner_tax_id
  UNION ALL SELECT 'amaSón Demo Chamartín', 'own', 'DEMO-P0002', '910000022', 'chamartin@amason.test', 'Calle de Alberto Alcocer 30', '28036', 40.457400, -3.677600, 150, 0.00, NULL
  UNION ALL SELECT 'Papelería Demo Centro', 'external', NULL, '910000014', 'info@papeleria-centro.amason.test', 'Calle de Fuencarral 70', '28004', 40.427600, -3.700500, 50, 8.00, 'DEMO-B0007'
  UNION ALL SELECT 'Kiosco Demo Plaza', 'external', NULL, '910000015', 'pablo@kiosco-plaza.amason.test', 'Plaza de Santa Ana 3', '28012', 40.414800, -3.700300, 20, 10.00, 'DEMO-B0008'
  UNION ALL SELECT 'Copistería Demo Retiro', 'external', NULL, '910000019', 'info@copisteria-retiro.amason.test', 'Calle de Alcalá 250', '28028', 40.428900, -3.664800, 30, 9.00, 'DEMO-B0009'
) v
LEFT JOIN dev_collaborator c ON c.tax_id = v.owner_tax_id
WHERE NOT EXISTS (SELECT 1 FROM dev_pickup_point p WHERE p.name = v.name)
  AND (v.type = 'own' OR EXISTS (SELECT 1 FROM dev_logistics_application a
       WHERE a.collaborator_id = c.id AND a.service = 'pickup_point' AND a.status = 'approved'));

INSERT INTO dev_pickup_point_hours (pickup_point_id, weekday, opens_at, closes_at)
SELECT p.id, d.weekday, IF(d.weekday = 6, '10:00:00', '09:00:00'), IF(d.weekday = 6, '14:00:00', '20:00:00')
FROM dev_pickup_point p
JOIN (SELECT 1 AS weekday UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
      UNION ALL SELECT 5 UNION ALL SELECT 6) d
WHERE p.name IN ('amaSón Demo Central', 'amaSón Demo Chamartín', 'Papelería Demo Centro', 'Kiosco Demo Plaza', 'Copistería Demo Retiro')
ON DUPLICATE KEY UPDATE closes_at = VALUES(closes_at);

-- ---------------------------------------------------------------------
-- Orders and their lines (what the sellers are owed)
-- ---------------------------------------------------------------------

INSERT INTO dev_customer_order (number, customer_id, order_date, channel, status)
SELECT o.number, c.id, @today + INTERVAL o.days DAY, 'web', 'registered'
FROM (
SELECT 'DEMO-ORD-001' AS number, 'DEMO-C0001' AS tax_id, -12 AS days
  UNION ALL SELECT 'DEMO-ORD-002', 'DEMO-C0003', -9
  UNION ALL SELECT 'DEMO-ORD-003', 'DEMO-C0004', -6
  UNION ALL SELECT 'DEMO-ORD-004', 'DEMO-C0005', -4
  UNION ALL SELECT 'DEMO-ORD-005', 'DEMO-C0006', -2
  UNION ALL SELECT 'DEMO-ORD-006', 'DEMO-C0002', -1
) o
JOIN dev_customer c ON c.tax_id = o.tax_id
WHERE NOT EXISTS (SELECT 1 FROM dev_customer_order x WHERE x.number = o.number);

-- Each line keeps the price and the VAT of the product of that day; the
-- trigger gives it the agreement of the seller. A product that was not loaded
-- (a seller without agreement) leaves no line, and an order that has lines is
-- not filled again.
INSERT INTO dev_order_line (order_id, product_id, quantity, unit_price_cents, vat_rate)
SELECT o.id, p.id, l.quantity, p.price_cents, p.vat_rate
FROM (
  SELECT 'x' AS number, 'x' AS tax_id, 'x' AS reference, 0 AS quantity FROM DUAL WHERE FALSE
  UNION ALL SELECT 'DEMO-ORD-001', 'DEMO-C0001', 'TEC-DEMO-01', 1
  UNION ALL SELECT 'DEMO-ORD-001', 'DEMO-C0001', 'TEC-DEMO-03', 1
  UNION ALL SELECT 'DEMO-ORD-002', 'DEMO-C0003', 'HOG-DEMO-01', 2
  UNION ALL SELECT 'DEMO-ORD-002', 'DEMO-C0003', 'HOG-DEMO-04', 1
  UNION ALL SELECT 'DEMO-ORD-002', 'DEMO-C0003', 'ALI-DEMO-01', 1
  UNION ALL SELECT 'DEMO-ORD-003', 'DEMO-C0004', 'LIB-DEMO-01', 5
  UNION ALL SELECT 'DEMO-ORD-003', 'DEMO-C0004', 'LIB-DEMO-02', 3
  UNION ALL SELECT 'DEMO-ORD-004', 'DEMO-C0005', 'MOD-DEMO-02', 1
  UNION ALL SELECT 'DEMO-ORD-004', 'DEMO-C0005', 'DEP-DEMO-01', 1
  UNION ALL SELECT 'DEMO-ORD-005', 'DEMO-C0006', 'TEC-DEMO-04', 2
  UNION ALL SELECT 'DEMO-ORD-005', 'DEMO-C0006', 'MOD-DEMO-03', 2
  UNION ALL SELECT 'DEMO-ORD-006', 'DEMO-C0002', 'ALI-DEMO-03', 4
  UNION ALL SELECT 'DEMO-ORD-006', 'DEMO-C0002', 'ALI-DEMO-04', 6
  UNION ALL SELECT 'DEMO-ORD-006', 'DEMO-C0002', 'DEP-DEMO-02', 2
) l
JOIN dev_customer_order o ON o.number = l.number
JOIN dev_product p ON p.reference = l.reference
WHERE NOT EXISTS (SELECT 1 FROM dev_order_line x WHERE x.order_id = o.id);

-- ---------------------------------------------------------------------
-- Shipments in every status, and the route of today
-- ---------------------------------------------------------------------

-- A rate for the parcels: the cheapest active one, and one only if there is none.
INSERT INTO dev_rate (type, name, max_weight_g, max_length_cm, max_width_cm, max_height_cm, price_cents)
SELECT 'parcel', 'Parcel up to 5 kg', 5000, 60, 40, 40, 650 FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_rate WHERE type = 'parcel' AND active = 1);
SET @rate = (SELECT id FROM dev_rate WHERE type = 'parcel' AND active = 1 ORDER BY price_cents, id LIMIT 1);
SET @rate_price = (SELECT price_cents FROM dev_rate WHERE id = @rate);

SET @vehicle = (SELECT id FROM dev_vehicle WHERE plate_number = 'DEMO-V01');
SET @point = (SELECT id FROM dev_pickup_point WHERE name = 'amaSón Demo Central');

-- Clean the previous demo day: the stops and routes of the demo vehicles, the
-- deliveries and the history of the demo parcels. Nothing else is touched.
DELETE FROM dev_route_stop
WHERE shipment_id IN (SELECT id FROM dev_shipment WHERE tracking_code LIKE 'AMDEMO%')
   OR route_id IN (SELECT r.id FROM dev_route r
                   JOIN dev_vehicle_assignment a ON a.id = r.assignment_id
                   JOIN dev_vehicle v ON v.id = a.vehicle_id WHERE v.plate_number LIKE 'DEMO-%');
DELETE FROM dev_route
WHERE assignment_id IN (SELECT a.id FROM dev_vehicle_assignment a
                        JOIN dev_vehicle v ON v.id = a.vehicle_id WHERE v.plate_number LIKE 'DEMO-%');
DELETE FROM dev_vehicle_assignment
WHERE vehicle_id IN (SELECT id FROM dev_vehicle WHERE plate_number LIKE 'DEMO-%');
DELETE FROM dev_delivery
WHERE shipment_id IN (SELECT id FROM dev_shipment WHERE tracking_code LIKE 'AMDEMO%');
DELETE FROM dev_shipment_status_history
WHERE shipment_id IN (SELECT id FROM dev_shipment WHERE tracking_code LIKE 'AMDEMO%');

-- `path` is the list of statuses that the parcel went through, and `age_h`
-- the hours since the first one.
DROP TEMPORARY TABLE IF EXISTS demo_shipment;
CREATE TEMPORARY TABLE demo_shipment (
  tracking_code VARCHAR(20) NOT NULL PRIMARY KEY,
  customer_tax_id VARCHAR(15) NOT NULL,
  recipient_name VARCHAR(150) NOT NULL,
  recipient_address VARCHAR(200) NOT NULL,
  recipient_postal_code CHAR(5) NOT NULL,
  latitude DECIMAL(9,6) NOT NULL,
  longitude DECIMAL(9,6) NOT NULL,
  weight_g INT NOT NULL,
  path VARCHAR(200) NOT NULL,
  age_h INT NOT NULL,
  recipient_email VARCHAR(150) NOT NULL,
  number INT NOT NULL,
  shipment_id INT NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

INSERT INTO demo_shipment (tracking_code, customer_tax_id, recipient_name, recipient_address, recipient_postal_code,
  latitude, longitude, weight_g, path, age_h, recipient_email, number) VALUES
  ('AMDEMO0001', 'DEMO-C0001', 'Marta Demo Receptora', 'Calle de Atocha 25', '28012', 40.412300, -3.699500, 1800, 'registered', 2, 'amason1@receptor.amason.test', 1),
  ('AMDEMO0002', 'DEMO-C0002', 'Jorge Demo Receptor', 'Paseo de la Castellana 120', '28046', 40.451500, -3.690300, 950, 'registered,paid', 5, 'amason2@receptor.amason.test', 2),
  ('AMDEMO0003', 'DEMO-C0003', 'Lucía Demo Receptora', 'Calle de Velázquez 80', '28006', 40.435700, -3.682600, 2400, 'registered,paid,in_warehouse', 8, 'amason3@receptor.amason.test', 3),
  ('AMDEMO0004', 'DEMO-C0001', 'Andrés Demo Receptor', 'Calle de Atocha 25', '28012', 40.412300, -3.699500, 1800, 'registered,paid,in_warehouse,assigned', 20, 'amason4@receptor.amason.test', 4),
  ('AMDEMO0005', 'DEMO-C0002', 'Beatriz Demo Receptora', 'Calle de Velázquez 80', '28006', 40.435700, -3.682600, 2400, 'registered,paid,in_warehouse,assigned', 20, 'amason5@receptor.amason.test', 5),
  ('AMDEMO0006', 'DEMO-C0003', 'Hugo Demo Receptor', 'Paseo de la Castellana 120', '28046', 40.451500, -3.690300, 950, 'registered,paid,in_warehouse,assigned', 20, 'amason6@receptor.amason.test', 6),
  ('AMDEMO0007', 'DEMO-C0004', 'Irene Demo Receptora', 'Calle de Goya 60', '28001', 40.425200, -3.677000, 1500, 'registered,paid,in_warehouse,assigned,out_for_delivery', 30, 'amason7@receptor.amason.test', 7),
  ('AMDEMO0008', 'DEMO-C0004', 'Pedro Demo Receptor', 'Calle de Segovia 15', '28005', 40.413800, -3.713900, 700, 'registered,paid,in_warehouse,assigned,out_for_delivery,delivered', 52, 'amason8@receptor.amason.test', 8),
  ('AMDEMO0009', 'DEMO-C0005', 'Nuria Demo Receptora', 'Calle de Alcalá 400', '28027', 40.440300, -3.638700, 3200, 'registered,paid,in_warehouse,assigned,out_for_delivery,delivered', 76, 'amason9@receptor.amason.test', 9),
  ('AMDEMO0010', 'DEMO-C0005', 'Óscar Demo Receptor', 'Calle de Atocha 25', '28012', 40.412300, -3.699500, 1100, 'registered,cancelled', 30, 'amason10@receptor.amason.test', 10),
  ('AMDEMO0011', 'DEMO-C0006', 'Rosa Demo Receptora', 'Calle de Goya 20', '28001', 40.424700, -3.683500, 600, 'registered,paid,in_warehouse,assigned,out_for_delivery,at_pickup_point', 54, 'amason11@receptor.amason.test', 11),
  ('AMDEMO0012', 'DEMO-C0006', 'Tomás Demo Receptor', 'Calle de Embajadores 100', '28045', 40.398500, -3.699800, 2100, 'registered,paid,in_warehouse,assigned,out_for_delivery,incident', 31, 'amason12@receptor.amason.test', 12),
  ('AMDEMO0013', 'DEMO-C0001', 'Samuel Demo Receptor', 'Calle de Goya 20', '28001', 40.424700, -3.683500, 1200, 'registered,paid,in_warehouse,assigned', 20, 'amason13@receptor.amason.test', 13),
  ('AMDEMO0014', 'DEMO-C0002', 'Valeria Demo Receptora', 'Calle de Goya 60', '28001', 40.425200, -3.677000, 850, 'registered,paid,in_warehouse', 6, 'amason14@receptor.amason.test', 14);

INSERT INTO dev_shipment
  (tracking_code, qr_code, customer_id, rate_id, sender_name, sender_address, recipient_name, recipient_email,
   recipient_phone, recipient_address, recipient_postal_code, recipient_city, destination_latitude,
   destination_longitude, suggested_vehicle_id, weight_g, amount_cents, created_by)
SELECT d.tracking_code, CONCAT('QR-', d.tracking_code), c.id, @rate, c.name, CONCAT(c.address, ', ', c.postal_code, ' Madrid'),
  d.recipient_name, d.recipient_email, CONCAT('6001000', LPAD(d.number, 2, '0')), d.recipient_address,
  d.recipient_postal_code, 'Madrid', d.latitude, d.longitude,
  IF(d.path LIKE '%assigned%', @vehicle, NULL), d.weight_g, @rate_price, @admin
FROM demo_shipment d
JOIN dev_customer c ON c.tax_id = d.customer_tax_id
WHERE NOT EXISTS (SELECT 1 FROM dev_shipment s WHERE s.tracking_code = d.tracking_code);

-- Two parcels go to the point of demo.punto: one waits there to be
-- collected, the other one arrives with the route of today.
UPDATE dev_shipment SET pickup_point_id = @point
WHERE tracking_code IN ('AMDEMO0011', 'AMDEMO0013');

-- The ids go to the temporary table first: a trigger of the history updates
-- `dev_shipment`, which the statement that inserts the history cannot read.
UPDATE demo_shipment d JOIN dev_shipment s ON s.tracking_code = d.tracking_code
SET d.shipment_id = s.id;

-- One row of history for each status of the path, from the oldest to the
-- newest: the last one is the status that the API and the web show.
INSERT INTO dev_shipment_status_history (shipment_id, sequence, status, comment, changed_at)
SELECT d.shipment_id, n.sequence, SUBSTRING_INDEX(SUBSTRING_INDEX(d.path, ',', n.sequence), ',', -1), 'Demo data',
  UTC_TIMESTAMP() - INTERVAL (d.age_h - (n.sequence - 1) * (d.age_h DIV 6 + 1)) HOUR
FROM demo_shipment d
JOIN (SELECT 1 AS sequence UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
      UNION ALL SELECT 5 UNION ALL SELECT 6) n
  ON n.sequence <= LENGTH(d.path) - LENGTH(REPLACE(d.path, ',', '')) + 1;

DROP TEMPORARY TABLE demo_shipment;

-- The route of today is driven by demo.repartidor.
INSERT INTO dev_vehicle_assignment (vehicle_id, driver_id, assignment_date, source, status, confirmed_by)
SELECT @vehicle, @driver, @today, 'manual', 'confirmed', @admin FROM DUAL
WHERE @vehicle IS NOT NULL AND @driver IS NOT NULL;
SET @assignment = (SELECT id FROM dev_vehicle_assignment WHERE vehicle_id = @vehicle AND assignment_date = @today
                   AND status <> 'cancelled' AND source <> 'rescue');

INSERT INTO dev_route (assignment_id, status, confirmed_by, confirmed_at)
SELECT @assignment, 'confirmed', @admin, UTC_TIMESTAMP() FROM DUAL WHERE @assignment IS NOT NULL;
SET @route = (SELECT id FROM dev_route WHERE assignment_id = @assignment);

INSERT INTO dev_route_stop (route_id, stop_order, type, shipment_id, pickup_point_id, estimated_time)
SELECT @route, o.stop_order, o.type,
  (SELECT id FROM dev_shipment WHERE tracking_code = o.tracking_code),
  IF(o.type = 'pickup_point', @point, NULL),
  TIMESTAMP(@today, o.estimated_time)
FROM (
  SELECT 1 AS stop_order, 'delivery' AS type, 'AMDEMO0004' AS tracking_code, '09:30:00' AS estimated_time
  UNION ALL SELECT 2, 'delivery', 'AMDEMO0005', '10:15:00'
  UNION ALL SELECT 3, 'delivery', 'AMDEMO0006', '11:00:00'
  UNION ALL SELECT 4, 'pickup_point', 'AMDEMO0013', '11:45:00'
) o
WHERE @route IS NOT NULL;

-- ---------------------------------------------------------------------
-- 3. Each account gets its demo row. They point to the same rows on every
--    run (the check above stops if a row has another account).
-- ---------------------------------------------------------------------

UPDATE dev_pickup_point p JOIN test_account t ON t.link_kind = 'pickup_point' AND p.name = t.link_key
JOIN dev_app_user u ON u.email = t.email
SET p.user_id = u.id, p.row_version = p.row_version + 1
WHERE p.user_id IS NULL;

UPDATE dev_collaborator c JOIN test_account t ON t.link_kind = 'collaborator' AND c.tax_id = t.link_key
JOIN dev_app_user u ON u.email = t.email
SET c.user_id = u.id
WHERE c.user_id IS NULL;

UPDATE dev_customer c JOIN test_account t ON t.link_kind = 'customer' AND c.tax_id = t.link_key
JOIN dev_app_user u ON u.email = t.email
SET c.user_id = u.id
WHERE c.user_id IS NULL;

COMMIT;

-- ---------------------------------------------------------------------
-- 4. Result. First the accounts: every column after the type must be 1,
--    and `has_data` says that the view does not open empty.
-- ---------------------------------------------------------------------

SELECT t.email, CAST(u.type AS CHAR) AS type,
  u.active,
  (t.role IS NULL OR EXISTS (SELECT 1 FROM dev_user_role ur JOIN dev_role r ON r.id = ur.role_id
     WHERE ur.user_id = u.id AND r.name = t.role)) AS has_role,
  CASE t.email
    WHEN 'demo.repartidor@amason.com' THEN EXISTS (SELECT 1 FROM dev_driver WHERE user_id = u.id AND available = 1)
    WHEN 'demo.punto@amason.com' THEN EXISTS (SELECT 1 FROM dev_pickup_point WHERE user_id = u.id AND active = 1)
    WHEN 'demo.cliente@amason.test' THEN EXISTS (SELECT 1 FROM dev_customer WHERE user_id = u.id AND active = 1)
    WHEN 'demo.vendedor@amason.test' THEN EXISTS (SELECT 1 FROM dev_v_collaborator WHERE user_id = u.id AND is_seller <> 0)
    ELSE 1 END AS view_ready,
  CASE t.email
    WHEN 'demo.repartidor@amason.com' THEN EXISTS (SELECT 1 FROM dev_vehicle_assignment a
      JOIN dev_driver d ON d.id = a.driver_id JOIN dev_route r ON r.assignment_id = a.id
      WHERE d.user_id = u.id AND a.assignment_date = @today)
    WHEN 'demo.punto@amason.com' THEN EXISTS (SELECT 1 FROM dev_shipment s
      JOIN dev_pickup_point p ON p.id = s.pickup_point_id WHERE p.user_id = u.id)
    WHEN 'demo.cliente@amason.test' THEN EXISTS (SELECT 1 FROM dev_customer_order o
      JOIN dev_customer c ON c.id = o.customer_id WHERE c.user_id = u.id)
    WHEN 'demo.vendedor@amason.test' THEN EXISTS (SELECT 1 FROM dev_product p
      JOIN dev_collaborator c ON c.id = p.collaborator_id WHERE c.user_id = u.id AND p.active = 1)
    ELSE 1 END AS has_data
FROM test_account t
JOIN dev_app_user u ON u.email = t.email
ORDER BY t.email;

-- What the demo has now.
SELECT 'customers' AS item, COUNT(*) AS total FROM dev_customer WHERE tax_id LIKE 'DEMO-C%'
UNION ALL SELECT 'sellers with an agreement in force', COUNT(*) FROM dev_v_collaborator WHERE tax_id LIKE 'DEMO-B%' AND is_seller = 1
UNION ALL SELECT 'suppliers', COUNT(*) FROM dev_supplier WHERE tax_id LIKE 'DEMO-S%'
UNION ALL SELECT 'products', COUNT(*) FROM dev_product WHERE reference LIKE '%-DEMO-%'
UNION ALL SELECT 'products in the store', COUNT(*) FROM dev_product p
  JOIN dev_v_collaborator c ON c.id = p.collaborator_id AND c.is_seller = 1 WHERE p.reference LIKE '%-DEMO-%' AND p.active = 1
UNION ALL SELECT 'vehicles', COUNT(*) FROM dev_vehicle WHERE plate_number LIKE 'DEMO-%'
UNION ALL SELECT 'pickup points', COUNT(*) FROM dev_pickup_point WHERE name LIKE '%Demo%'
UNION ALL SELECT 'orders', COUNT(*) FROM dev_customer_order WHERE number LIKE 'DEMO-%'
UNION ALL SELECT 'order lines', COUNT(*) FROM dev_order_line l JOIN dev_customer_order o ON o.id = l.order_id WHERE o.number LIKE 'DEMO-%'
UNION ALL SELECT 'shipments', COUNT(*) FROM dev_shipment WHERE tracking_code LIKE 'AMDEMO%'
UNION ALL SELECT 'stops of the route of today', COUNT(*) FROM dev_route_stop WHERE route_id = @route;

-- The parcels by status.
SELECT status, COUNT(*) AS parcels FROM dev_v_shipment WHERE tracking_code LIKE 'AMDEMO%' GROUP BY status ORDER BY status;

-- The route of today.
SELECT a.assignment_date, v.plate_number, u.email AS driver, r.status AS route_status,
  s.stop_order, s.type, s.status AS stop_status, s.estimated_time
FROM dev_vehicle_assignment a
JOIN dev_vehicle v ON v.id = a.vehicle_id
JOIN dev_driver d ON d.id = a.driver_id
JOIN dev_app_user u ON u.id = d.user_id
JOIN dev_route r ON r.assignment_id = a.id
JOIN dev_route_stop s ON s.route_id = r.id
WHERE v.plate_number LIKE 'DEMO-%' AND a.assignment_date = @today
ORDER BY s.stop_order;

DROP TEMPORARY TABLE test_account;
