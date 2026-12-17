-- =====================================================================
-- amasOn: demo data for the final demo (#264)
--
-- THIS SCRIPT LOADS TEST DATA. Everything in it is invented: names, tax IDs,
-- addresses, plates and e-mails (all `@amason.test`) are not real, and the
-- addresses and coordinates are only streets and squares of Madrid.
--
-- It loads, with the `dev_` prefix:
--
--   - Departments, permissions and three demo roles (only what is missing).
--   - One account for each way of using the application, all with the same
--     demo password (see "Demo accounts" below).
--   - 3 sellers with an agreement in force, and 9 of their products (so the
--     public store has a catalogue), in Spanish and, if 0005 was run, in
--     English. Also 3 products of amasOn itself.
--   - 4 vehicles (motorbike, 2 vans, truck) and 3 drivers.
--   - 3 pickup points (1 own, 2 outside ones) with their opening hours.
--   - The route of TODAY: one driver, one van, three deliveries and one stop
--     at a pickup point, with the parcels in the status `assigned`.
--
-- Demo accounts. The password of all of them is `Demo-Amason-2026` (an
-- Argon2id hash, like the one the API writes):
--
--   demo.admin@amason.test      administrator: every section
--   demo.gestion@amason.test    administration: billing, sellers, marketplace,
--                               payouts, orders, customers
--   demo.logistica@amason.test  logistics manager: shipments, routes, live map,
--                               fleet, collaborators, pickup points
--   demo.conductor1@amason.test driver of the route of today (also
--   demo.conductor2@amason.test  conductor2 and conductor3, without route)
--   demo.conductor3@amason.test
--   demo.vendedor@amason.test   seller (collaborator with an agreement in force)
--   demo.punto@amason.test      pickup point (collaborator approved as one)
--   demo.cliente@amason.test    customer
--
-- Why it is safe to run again: every row is found by its natural key (e-mail,
-- tax ID, plate, reference, tracking code), so a second run updates what the
-- first one loaded and adds nothing twice. It also puts the demo back in its
-- starting point: it unlocks and reactivates the accounts, gives their demo
-- password back, restores a suspended agreement, and deletes and creates again
-- the route of the demo vehicles and the history of the demo parcels, dated
-- today (day of Europe/Madrid). Run it the evening before the demo, or the
-- morning of it, to have a route dated that day.
--
-- It does not change the schema and it never touches a row that does not
-- belong to the demo. If the departments, permissions, rates and vehicle types
-- already exist (the database team may have changed them), it leaves them as
-- they are: only what is missing is created. The `dev_` and not the `prod`
-- tables: the demo is not loaded in production.
--
-- Run it with "stop on error" on, with the connection in utf8mb4 (the names
-- have accents) and after 0001 to 0007. It is one transaction: if it stops
-- before the end, close the connection and nothing is changed.
--
--   mariadb --default-character-set=utf8mb4 ... < 0009_load_demo_data.sql
--
-- The contracts of the sellers are records of documents without a file.
--
-- Rollback: there is no script that removes the demo, on purpose: deleting
-- sellers and agreements must be a conscious decision. Make a backup first.
-- The demo rows are the ones with an `@amason.test` e-mail, a tax ID that
-- starts with `DEMO`, a reference or plate that starts with `DEMO-` and a
-- tracking code that starts with `AMDEMO`.
-- =====================================================================

-- USE your_database;

SET NAMES utf8mb4;

-- Argon2id of the demo password, with the parameters of the API (19 MiB, 2
-- passes, 1 lane). The salt is the same for every account: it is a demo.
SET @demo_hash = '$argon2id$v=19$m=19456,t=2,p=1$idplSbT3chle2DSuhWxWew$81irYXrdVorwKeRQtOU1h1Rbcmu5YHX9YkC+K1QI7PI';

-- Today in Madrid, as the API computes it. If the server has no time zone
-- tables, CONVERT_TZ gives NULL and we add one hour (winter time), which is
-- when the demo is.
SET @today = DATE(IFNULL(
  CONVERT_TZ(UTC_TIMESTAMP(), '+00:00', 'Europe/Madrid'),
  UTC_TIMESTAMP() + INTERVAL 1 HOUR));

START TRANSACTION;

-- ---------------------------------------------------------------------
-- Departments and permissions (only what is missing)
-- ---------------------------------------------------------------------

INSERT INTO dev_department (name, description)
SELECT v.name, v.description
FROM (SELECT 'Logística' AS name, 'Envíos, rutas y flota' AS description
      UNION ALL SELECT 'Administración', 'Vendedores, pagos y facturación'
      UNION ALL SELECT 'Comercial', 'Clientes y pedidos') v
WHERE NOT EXISTS (SELECT 1 FROM dev_department d WHERE d.name = v.name);

SET @logistics = (SELECT id FROM dev_department WHERE name = 'Logística');
SET @administration = (SELECT id FROM dev_department WHERE name = 'Administración');

-- The department of a new permission follows docs/specification.md,
-- "Permission catalogue". An existing code keeps the one it has.
INSERT INTO dev_permission (code, description, department_id)
SELECT v.code, v.description, v.department_id
FROM (
  SELECT 'billing.issue' AS code, 'Crear albaranes y facturas a mano' AS description, @administration AS department_id
  UNION ALL SELECT 'marketplace.agreements.manage', 'Validar vendedores y gestionar sus acuerdos', @administration
  UNION ALL SELECT 'payouts.manage', 'Ver y marcar como pagados los pagos a vendedores', @administration
  UNION ALL SELECT 'customers.manage', 'Crear, editar y desactivar clientes', NULL
  UNION ALL SELECT 'orders.manage', 'Registrar, editar y cancelar pedidos', NULL
  UNION ALL SELECT 'folders.manage', 'Create and delete folders', NULL
  UNION ALL SELECT 'tracking.view', 'Ver el mapa en vivo', NULL
  UNION ALL SELECT 'shipments.manage', 'Gestionar envíos, tarifas, almacén y rutas', @logistics
  UNION ALL SELECT 'fleet.manage', 'Crear, editar y desactivar vehículos', @logistics
  UNION ALL SELECT 'routes.drive', 'Ver y recorrer la ruta propia del día', @logistics
  UNION ALL SELECT 'settings.manage', 'Crear y editar puntos de recogida', @logistics
  UNION ALL SELECT 'logistics.collaborators.approve', 'Aprobar, rechazar y revocar repartidores y puntos de recogida externos', @logistics
) v
WHERE NOT EXISTS (SELECT 1 FROM dev_permission p WHERE p.code = v.code);

-- ---------------------------------------------------------------------
-- Accounts
-- ---------------------------------------------------------------------

-- The administrator goes first: it is the creator of roles and the one that
-- records the agreements.
INSERT INTO dev_app_user (email, password_hash, name, last_name, type, department_id, is_department_head)
VALUES ('demo.admin@amason.test', @demo_hash, 'Alba', 'Demo Administradora', 'admin', NULL, 0)
ON DUPLICATE KEY UPDATE password_hash = VALUES(password_hash), type = VALUES(type),
  active = 1, failed_attempts = 0, locked_until = NULL;
SET @admin = (SELECT id FROM dev_app_user WHERE email = 'demo.admin@amason.test');

INSERT INTO dev_app_user (email, password_hash, name, last_name, phone, type, department_id, is_department_head)
VALUES
  ('demo.gestion@amason.test',    @demo_hash, 'Gema',   'Demo Gestión',   '600000001', 'employee', @administration, 1),
  ('demo.logistica@amason.test',  @demo_hash, 'Luis',   'Demo Logística', '600000002', 'employee', @logistics,      1),
  ('demo.conductor1@amason.test', @demo_hash, 'Carlos', 'Demo Conductor', '600000003', 'employee', @logistics,      0),
  ('demo.conductor2@amason.test', @demo_hash, 'Carmen', 'Demo Conductora','600000004', 'employee', @logistics,      0),
  ('demo.conductor3@amason.test', @demo_hash, 'Cesar',  'Demo Conductor', '600000005', 'employee', @logistics,      0),
  ('demo.vendedor@amason.test',   @demo_hash, 'Vera',   'Demo Vendedora', '600000006', 'collaborator', NULL,        0),
  ('demo.punto@amason.test',      @demo_hash, 'Paco',   'Demo Punto',     '600000007', 'collaborator', NULL,        0),
  ('demo.cliente@amason.test',    @demo_hash, 'Clara',  'Demo Cliente',   '600000008', 'customer',     NULL,        0)
ON DUPLICATE KEY UPDATE password_hash = VALUES(password_hash), type = VALUES(type),
  department_id = VALUES(department_id), is_department_head = VALUES(is_department_head),
  active = 1, failed_attempts = 0, locked_until = NULL;

-- Three roles for the demo. They have no department, so they work for the
-- employees of the department of each permission. The administrator needs
-- none: it passes every check.
INSERT INTO dev_role (name, department_id, description, created_by)
SELECT v.name, NULL, v.description, @admin
FROM (SELECT 'Demo gestión' AS name, 'Demo: administración y ventas' AS description
      UNION ALL SELECT 'Demo logística', 'Demo: responsable de logística'
      UNION ALL SELECT 'Demo conductor', 'Demo: conductor de ruta') v
WHERE NOT EXISTS (SELECT 1 FROM dev_role r WHERE r.name = v.name AND r.department_id IS NULL);

INSERT INTO dev_role_permission (role_id, permission_id)
SELECT r.id, p.id
FROM (
  SELECT 'Demo gestión' AS role_name, 'billing.issue' AS code
  UNION ALL SELECT 'Demo gestión', 'marketplace.agreements.manage'
  UNION ALL SELECT 'Demo gestión', 'payouts.manage'
  UNION ALL SELECT 'Demo gestión', 'customers.manage'
  UNION ALL SELECT 'Demo gestión', 'orders.manage'
  UNION ALL SELECT 'Demo gestión', 'folders.manage'
  UNION ALL SELECT 'Demo logística', 'shipments.manage'
  UNION ALL SELECT 'Demo logística', 'tracking.view'
  UNION ALL SELECT 'Demo logística', 'fleet.manage'
  UNION ALL SELECT 'Demo logística', 'settings.manage'
  UNION ALL SELECT 'Demo logística', 'logistics.collaborators.approve'
  UNION ALL SELECT 'Demo logística', 'folders.manage'
  UNION ALL SELECT 'Demo conductor', 'routes.drive'
) g
JOIN dev_role r ON r.name = g.role_name AND r.department_id IS NULL
JOIN dev_permission p ON p.code = g.code
ON DUPLICATE KEY UPDATE role_id = dev_role_permission.role_id;

INSERT INTO dev_user_role (user_id, role_id, assigned_by)
SELECT u.id, r.id, @admin
FROM (
  SELECT 'demo.gestion@amason.test' AS email, 'Demo gestión' AS role_name
  UNION ALL SELECT 'demo.logistica@amason.test', 'Demo logística'
  UNION ALL SELECT 'demo.conductor1@amason.test', 'Demo conductor'
  UNION ALL SELECT 'demo.conductor2@amason.test', 'Demo conductor'
  UNION ALL SELECT 'demo.conductor3@amason.test', 'Demo conductor'
) g
JOIN dev_app_user u ON u.email = g.email
JOIN dev_role r ON r.name = g.role_name AND r.department_id IS NULL
ON DUPLICATE KEY UPDATE assigned_by = dev_user_role.assigned_by;

-- ---------------------------------------------------------------------
-- Customers
-- ---------------------------------------------------------------------

INSERT INTO dev_customer (type, tax_id, name, email, phone, address, postal_code, city, latitude, longitude, user_id)
VALUES
  ('individual', 'DEMO-C0001', 'Clara Demo Cliente', 'demo.cliente@amason.test', '600000008',
   'Calle de Alcalá 100', '28009', 'Madrid', 40.423400, -3.678000,
   (SELECT id FROM dev_app_user WHERE email = 'demo.cliente@amason.test')),
  ('company', 'DEMO-C0002', 'Distribuciones Demo S.L.', 'compras@distribuciones-demo.amason.test', '910000002',
   'Calle de Serrano 50', '28001', 'Madrid', 40.430500, -3.687900, NULL)
ON DUPLICATE KEY UPDATE name = VALUES(name), user_id = VALUES(user_id), active = 1;

-- ---------------------------------------------------------------------
-- Collaborators: 3 sellers, 2 pickup points
-- ---------------------------------------------------------------------

INSERT INTO dev_collaborator (type, tax_id, legal_name, trade_name, email, phone, address, postal_code, city, iban, user_id)
VALUES
  ('company', 'DEMO-B0001', 'Tienda Demo Norte S.L.', 'Tienda Demo Norte', 'ventas@tienda-norte.amason.test', '910000011',
   'Calle de Bravo Murillo 20', '28015', 'Madrid', 'ES0000000000000000000001',
   (SELECT id FROM dev_app_user WHERE email = 'demo.vendedor@amason.test')),
  ('individual', 'DEMO-B0002', 'Sofía Demo Artesana', 'Artesanía Demo Sur', 'hola@artesania-sur.amason.test', '910000012',
   'Calle de Embajadores 40', '28012', 'Madrid', 'ES0000000000000000000002', NULL),
  ('company', 'DEMO-B0003', 'Moda Demo Este S.L.', 'Ropa Demo Este', 'info@ropa-este.amason.test', '910000013',
   'Calle de O''Donnell 30', '28009', 'Madrid', 'ES0000000000000000000003', NULL),
  ('company', 'DEMO-B0004', 'Papelería Demo Centro S.L.', 'Papelería Demo Centro', 'info@papeleria-centro.amason.test', '910000014',
   'Calle de Fuencarral 70', '28004', 'Madrid', NULL,
   (SELECT id FROM dev_app_user WHERE email = 'demo.punto@amason.test')),
  ('individual', 'DEMO-B0005', 'Pablo Demo Quiosco', 'Kiosco Demo Plaza', 'pablo@kiosco-plaza.amason.test', '910000015',
   'Plaza de Santa Ana 3', '28012', 'Madrid', NULL, NULL)
ON DUPLICATE KEY UPDATE legal_name = VALUES(legal_name), user_id = VALUES(user_id), active = 1;

-- A seller needs an agreement in force: the contract (a document record in a
-- folder), a negotiation step that is accepted, and the agreement itself.
INSERT INTO dev_folder (name, parent_folder_id, department_id, customer_id, owner_id)
SELECT 'Demo contracts', NULL, NULL, NULL, @admin FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_folder WHERE name = 'Demo contracts' AND parent_folder_id IS NULL);
SET @contracts_folder = (SELECT id FROM dev_folder WHERE name = 'Demo contracts' AND parent_folder_id IS NULL);

INSERT INTO dev_document (folder_id, name, file_path, mime_type, size_bytes, owner_id)
SELECT @contracts_folder, CONCAT('demo-contract-', c.tax_id, '.pdf'),
  CONCAT('demo/contracts/', c.tax_id, '.pdf'), 'application/pdf', 1024, @admin
FROM dev_collaborator c
WHERE c.tax_id IN ('DEMO-B0001', 'DEMO-B0002', 'DEMO-B0003')
  AND NOT EXISTS (SELECT 1 FROM dev_document d
                  WHERE d.folder_id = @contracts_folder AND d.name = CONCAT('demo-contract-', c.tax_id, '.pdf'));

-- An agreement is born in negotiation; a second run does not add another one.
INSERT INTO dev_sales_agreement (collaborator_id, status)
SELECT c.id, 'negotiating' FROM dev_collaborator c
WHERE c.tax_id IN ('DEMO-B0001', 'DEMO-B0002', 'DEMO-B0003')
  AND NOT EXISTS (SELECT 1 FROM dev_sales_agreement a WHERE a.collaborator_id = c.id);

INSERT INTO dev_sales_negotiation_step
  (agreement_id, sequence, proposed_by, commission_pct, payout_day, start_date, comment, recorded_by)
SELECT a.id, 1, 'amason', 12.00, 5, @today - INTERVAL 30 DAY, 'Demo terms', @admin
FROM dev_sales_agreement a
JOIN dev_collaborator c ON c.id = a.collaborator_id
WHERE c.tax_id IN ('DEMO-B0001', 'DEMO-B0002', 'DEMO-B0003')
  AND a.status = 'negotiating'
  AND NOT EXISTS (SELECT 1 FROM dev_sales_negotiation_step s WHERE s.agreement_id = a.id);

UPDATE dev_sales_agreement a
JOIN dev_collaborator c ON c.id = a.collaborator_id
JOIN dev_document d ON d.folder_id = @contracts_folder AND d.name = CONCAT('demo-contract-', c.tax_id, '.pdf')
SET a.status = 'agreed', a.accepted_sequence = 1, a.contract_document_id = d.id, a.negotiated_by = @admin
WHERE c.tax_id IN ('DEMO-B0001', 'DEMO-B0002', 'DEMO-B0003')
  AND a.status = 'negotiating';

-- Back to the starting point: a seller that was suspended in a rehearsal.
UPDATE dev_sales_agreement a
JOIN dev_collaborator c ON c.id = a.collaborator_id
SET a.status = 'agreed', a.status_reason = NULL
WHERE c.tax_id IN ('DEMO-B0001', 'DEMO-B0002', 'DEMO-B0003') AND a.status = 'suspended';

-- Outside pickup points are approved by logistics.
INSERT INTO dev_logistics_application (collaborator_id, service, status, reviewed_by, reviewed_at)
SELECT c.id, 'pickup_point', 'approved', @admin, UTC_TIMESTAMP()
FROM dev_collaborator c
WHERE c.tax_id IN ('DEMO-B0004', 'DEMO-B0005')
  AND NOT EXISTS (SELECT 1 FROM dev_logistics_application a
                  WHERE a.collaborator_id = c.id AND a.service = 'pickup_point' AND a.status IN ('pending', 'approved'));

-- ---------------------------------------------------------------------
-- Products
-- ---------------------------------------------------------------------

DROP TEMPORARY TABLE IF EXISTS demo_product;
CREATE TEMPORARY TABLE demo_product (
  reference VARCHAR(40) NOT NULL PRIMARY KEY,
  seller_tax_id VARCHAR(15) NULL,
  name_es VARCHAR(150) NOT NULL,
  description_es TEXT NOT NULL,
  name_en VARCHAR(150) NOT NULL,
  description_en TEXT NOT NULL,
  price_cents INT NOT NULL,
  weight_g INT NOT NULL,
  stock INT NOT NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

INSERT INTO demo_product VALUES
  ('DEMO-NOR-001', 'DEMO-B0001', 'Ratón inalámbrico', 'Ratón ergonómico de 2,4 GHz con receptor USB y pilas incluidas.',
   'Wireless mouse', 'Ergonomic 2.4 GHz mouse with USB receiver and batteries included.', 1599, 90, 40),
  ('DEMO-NOR-002', 'DEMO-B0001', 'Teclado compacto', 'Teclado compacto con teclas silenciosas y conexión Bluetooth.',
   'Compact keyboard', 'Compact keyboard with quiet keys and Bluetooth connection.', 2999, 450, 25),
  ('DEMO-NOR-003', 'DEMO-B0001', 'Soporte para portátil', 'Soporte de aluminio plegable y regulable en altura.',
   'Laptop stand', 'Foldable aluminium stand with adjustable height.', 2450, 700, 18),
  ('DEMO-SUR-001', 'DEMO-B0002', 'Taza de cerámica artesanal', 'Taza de 350 ml hecha y esmaltada a mano.',
   'Handmade ceramic mug', 'Handmade, hand-glazed 350 ml mug.', 1250, 380, 60),
  ('DEMO-SUR-002', 'DEMO-B0002', 'Cuenco de barro', 'Cuenco de barro cocido para servir, apto para el horno.',
   'Clay bowl', 'Fired clay serving bowl, oven safe.', 1890, 620, 30),
  ('DEMO-SUR-003', 'DEMO-B0002', 'Jarrón pintado a mano', 'Jarrón de 25 cm con decoración pintada a mano.',
   'Hand-painted vase', '25 cm vase with hand-painted decoration.', 3450, 900, 12),
  ('DEMO-EST-001', 'DEMO-B0003', 'Camiseta de algodón', 'Camiseta unisex de algodón orgánico, talla única de demostración.',
   'Cotton T-shirt', 'Unisex organic cotton T-shirt, one demo size.', 1500, 180, 80),
  ('DEMO-EST-002', 'DEMO-B0003', 'Sudadera con capucha', 'Sudadera con capucha y bolsillo canguro, tejido de felpa.',
   'Hooded sweatshirt', 'Hooded sweatshirt with kangaroo pocket, fleece fabric.', 3490, 650, 35),
  ('DEMO-EST-003', 'DEMO-B0003', 'Gorra bordada', 'Gorra de algodón con el logotipo bordado.',
   'Embroidered cap', 'Cotton cap with embroidered logo.', 1290, 110, 50),
  ('DEMO-AMA-001', NULL, 'Caja de embalaje M', 'Caja de cartón de doble pared, 40 x 30 x 25 cm.',
   'Packing box M', 'Double-wall cardboard box, 40 x 30 x 25 cm.', 399, 350, 500),
  ('DEMO-AMA-002', NULL, 'Cinta adhesiva de embalaje', 'Rollo de 66 m de cinta adhesiva marrón.',
   'Packing tape', '66 m roll of brown adhesive tape.', 249, 200, 300),
  ('DEMO-AMA-003', NULL, 'Sobre acolchado', 'Sobre acolchado para envíos pequeños, 22 x 33 cm.',
   'Padded envelope', 'Padded envelope for small parcels, 22 x 33 cm.', 129, 40, 800);

-- A marketplace product has a seller with an agreement in force, which the
-- trigger checks: the agreements above are already agreed.
INSERT INTO dev_product
  (collaborator_id, reference, name, description, is_own, price_cents, vat_rate, weight_g, stock, min_stock)
SELECT c.id, p.reference, p.name_es, p.description_es, p.seller_tax_id IS NULL, p.price_cents, 21.00,
  p.weight_g, p.stock, 5
FROM demo_product p
LEFT JOIN dev_collaborator c ON c.tax_id = p.seller_tax_id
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

-- ---------------------------------------------------------------------
-- Vehicles and drivers
-- ---------------------------------------------------------------------

INSERT INTO dev_vehicle_type (type, required_license)
VALUES ('motorbike', 'A'), ('van', 'B'), ('truck', 'C')
ON DUPLICATE KEY UPDATE type = dev_vehicle_type.type;

INSERT INTO dev_vehicle_model (make, model)
VALUES ('Ford', 'Transit'), ('Mercedes-Benz', 'Sprinter'), ('Honda', 'PCX 125'), ('Iveco', 'Daily')
ON DUPLICATE KEY UPDATE make = dev_vehicle_model.make;

INSERT INTO dev_vehicle (plate_number, type, model_id, max_load_kg, max_volume_m3, mileage, inspection_date, next_service_date, notes)
VALUES
  ('DEMO-V01', 'van', (SELECT id FROM dev_vehicle_model WHERE make = 'Ford' AND model = 'Transit'),
   1200.00, 11.00, 42000, @today + INTERVAL 200 DAY, @today + INTERVAL 90 DAY, 'Demo vehicle'),
  ('DEMO-V02', 'van', (SELECT id FROM dev_vehicle_model WHERE make = 'Mercedes-Benz' AND model = 'Sprinter'),
   1000.00, 10.50, 61000, @today + INTERVAL 120 DAY, @today + INTERVAL 60 DAY, 'Demo vehicle'),
  ('DEMO-M01', 'motorbike', (SELECT id FROM dev_vehicle_model WHERE make = 'Honda' AND model = 'PCX 125'),
   20.00, 0.10, 8000, @today + INTERVAL 300 DAY, @today + INTERVAL 150 DAY, 'Demo vehicle'),
  ('DEMO-T01', 'truck', (SELECT id FROM dev_vehicle_model WHERE make = 'Iveco' AND model = 'Daily'),
   3500.00, 20.00, 120000, @today + INTERVAL 80 DAY, @today + INTERVAL 30 DAY, 'Demo vehicle')
ON DUPLICATE KEY UPDATE type = VALUES(type), model_id = VALUES(model_id), max_load_kg = VALUES(max_load_kg),
  max_volume_m3 = VALUES(max_volume_m3), status = 'active';

INSERT INTO dev_driver (user_id, available, unavailable_reason)
SELECT u.id, 1, NULL FROM dev_app_user u
WHERE u.email IN ('demo.conductor1@amason.test', 'demo.conductor2@amason.test', 'demo.conductor3@amason.test')
ON DUPLICATE KEY UPDATE available = 1, unavailable_reason = NULL;

INSERT INTO dev_driver_license (driver_id, license)
SELECT d.id, g.license
FROM (
  SELECT 'demo.conductor1@amason.test' AS email, 'B' AS license
  UNION ALL SELECT 'demo.conductor2@amason.test', 'B'
  UNION ALL SELECT 'demo.conductor2@amason.test', 'A'
  UNION ALL SELECT 'demo.conductor3@amason.test', 'B'
  UNION ALL SELECT 'demo.conductor3@amason.test', 'C'
) g
JOIN dev_app_user u ON u.email = g.email
JOIN dev_driver d ON d.user_id = u.id
ON DUPLICATE KEY UPDATE license = dev_driver_license.license;

-- ---------------------------------------------------------------------
-- Pickup points and their opening hours
-- ---------------------------------------------------------------------

INSERT INTO dev_pickup_point
  (name, type, tax_id, phone, email, address, postal_code, city, latitude, longitude, capacity,
   commission_pct, user_id, collaborator_id, created_by)
SELECT v.name, v.type, v.tax_id, v.phone, v.email, v.address, v.postal_code, v.city, v.latitude, v.longitude,
  v.capacity, v.commission_pct, NULL, c.id, @admin
FROM (
  SELECT 'amaSón Demo Central' AS name, 'own' AS type, 'DEMO-P0001' AS tax_id, '910000021' AS phone,
    'central@amason.test' AS email, 'Calle de Goya 20' AS address, '28001' AS postal_code, 'Madrid' AS city,
    40.424700 AS latitude, -3.683500 AS longitude, 200 AS capacity, 0.00 AS commission_pct, NULL AS tax_id_owner
  UNION ALL SELECT 'Papelería Demo Centro', 'external', NULL, '910000014', 'info@papeleria-centro.amason.test',
    'Calle de Fuencarral 70', '28004', 'Madrid', 40.427600, -3.700500, 50, 8.00, 'DEMO-B0004'
  UNION ALL SELECT 'Kiosco Demo Plaza', 'external', NULL, '910000015', 'pablo@kiosco-plaza.amason.test',
    'Plaza de Santa Ana 3', '28012', 'Madrid', 40.414800, -3.700300, 20, 10.00, 'DEMO-B0005'
) v
LEFT JOIN dev_collaborator c ON c.tax_id = v.tax_id_owner
WHERE NOT EXISTS (SELECT 1 FROM dev_pickup_point p WHERE p.name = v.name);

INSERT INTO dev_pickup_point_hours (pickup_point_id, weekday, opens_at, closes_at)
SELECT p.id, d.weekday, IF(d.weekday = 6, '10:00:00', '09:00:00'), IF(d.weekday = 6, '14:00:00', '20:00:00')
FROM dev_pickup_point p
JOIN (SELECT 1 AS weekday UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
      UNION ALL SELECT 5 UNION ALL SELECT 6) d
WHERE p.name IN ('amaSón Demo Central', 'Papelería Demo Centro', 'Kiosco Demo Plaza')
ON DUPLICATE KEY UPDATE closes_at = VALUES(closes_at);

-- ---------------------------------------------------------------------
-- The route of today
-- ---------------------------------------------------------------------

-- A rate for the parcels: the cheapest active one, and one only if there is none.
INSERT INTO dev_rate (type, name, max_weight_g, max_length_cm, max_width_cm, max_height_cm, price_cents)
SELECT 'parcel', 'Parcel up to 5 kg', 5000, 60, 40, 40, 650 FROM DUAL
WHERE NOT EXISTS (SELECT 1 FROM dev_rate WHERE type = 'parcel' AND active = 1);
SET @rate = (SELECT id FROM dev_rate WHERE type = 'parcel' AND active = 1 ORDER BY price_cents, id LIMIT 1);

SET @vehicle = (SELECT id FROM dev_vehicle WHERE plate_number = 'DEMO-V01');
SET @driver = (SELECT d.id FROM dev_driver d JOIN dev_app_user u ON u.id = d.user_id
               WHERE u.email = 'demo.conductor1@amason.test');
SET @logistics_manager = (SELECT id FROM dev_app_user WHERE email = 'demo.logistica@amason.test');
SET @sender = (SELECT id FROM dev_customer WHERE tax_id = 'DEMO-C0002');
SET @point = (SELECT id FROM dev_pickup_point WHERE name = 'Papelería Demo Centro');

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

INSERT INTO dev_shipment
  (tracking_code, qr_code, customer_id, rate_id, sender_name, sender_address, recipient_name, recipient_email,
   recipient_phone, recipient_address, recipient_postal_code, recipient_city, destination_latitude,
   destination_longitude, suggested_vehicle_id, weight_g, amount_cents, created_by)
SELECT v.tracking_code, CONCAT('QR-', v.tracking_code), @sender, @rate, 'Distribuciones Demo S.L.',
  'Calle de Serrano 50, 28001 Madrid', v.recipient_name, v.recipient_email, v.recipient_phone,
  v.recipient_address, v.recipient_postal_code, 'Madrid', v.latitude, v.longitude, @vehicle, v.weight_g,
  650, @logistics_manager
FROM (
  SELECT 'AMDEMO0001' AS tracking_code, 'Marta Demo Receptora' AS recipient_name,
    'marta@receptor.amason.test' AS recipient_email, '600100001' AS recipient_phone,
    'Calle de Atocha 25' AS recipient_address, '28012' AS recipient_postal_code,
    40.412300 AS latitude, -3.699500 AS longitude, 1800 AS weight_g
  UNION ALL SELECT 'AMDEMO0002', 'Jorge Demo Receptor', 'jorge@receptor.amason.test', '600100002',
    'Paseo de la Castellana 120', '28046', 40.451500, -3.690300, 950
  UNION ALL SELECT 'AMDEMO0003', 'Lucía Demo Receptora', 'lucia@receptor.amason.test', '600100003',
    'Calle de Velázquez 80', '28006', 40.435700, -3.682600, 2400
  UNION ALL SELECT 'AMDEMO0004', 'Papelería Demo Centro', 'info@papeleria-centro.amason.test', '910000014',
    'Calle de Fuencarral 70', '28004', 40.427600, -3.700500, 1200
) v
WHERE NOT EXISTS (SELECT 1 FROM dev_shipment s WHERE s.tracking_code = v.tracking_code);

-- The parcel of the pickup point is the one that goes to it.
UPDATE dev_shipment SET pickup_point_id = @point WHERE tracking_code = 'AMDEMO0004';

-- Four statuses for each parcel, ending in `assigned`, as after the scan and
-- the assignment in the warehouse.
INSERT INTO dev_shipment_status_history (shipment_id, sequence, status, user_id, comment, changed_at)
SELECT s.id, h.sequence, h.status, @logistics_manager, 'Demo data',
  UTC_TIMESTAMP() - INTERVAL (5 - h.sequence) HOUR
FROM dev_shipment s
JOIN (SELECT 1 AS sequence, 'registered' AS status UNION ALL SELECT 2, 'paid'
      UNION ALL SELECT 3, 'in_warehouse' UNION ALL SELECT 4, 'assigned') h
WHERE s.tracking_code LIKE 'AMDEMO%';

INSERT INTO dev_vehicle_assignment (vehicle_id, driver_id, assignment_date, source, status, confirmed_by)
VALUES (@vehicle, @driver, @today, 'manual', 'confirmed', @logistics_manager);
SET @assignment = LAST_INSERT_ID();

INSERT INTO dev_route (assignment_id, status, confirmed_by, confirmed_at)
VALUES (@assignment, 'confirmed', @logistics_manager, UTC_TIMESTAMP());
SET @route = LAST_INSERT_ID();

INSERT INTO dev_route_stop (route_id, stop_order, type, shipment_id, pickup_point_id, estimated_time)
SELECT @route, o.stop_order, o.type,
  (SELECT id FROM dev_shipment WHERE tracking_code = o.tracking_code),
  IF(o.type = 'pickup_point', @point, NULL),
  TIMESTAMP(@today, o.estimated_time)
FROM (
  SELECT 1 AS stop_order, 'delivery' AS type, 'AMDEMO0001' AS tracking_code, '09:30:00' AS estimated_time
  UNION ALL SELECT 2, 'delivery', 'AMDEMO0003', '10:15:00'
  UNION ALL SELECT 3, 'delivery', 'AMDEMO0002', '11:00:00'
  UNION ALL SELECT 4, 'pickup_point', NULL, '11:45:00'
) o;

COMMIT;

-- ---------------------------------------------------------------------
-- Result: what each demo account can open, as the API computes it (the
-- permissions of its roles that work for its department, or all of them for
-- an administrator), and the services of the collaborators.
-- ---------------------------------------------------------------------

SELECT u.email, u.type, COALESCE(d.name, '-') AS department, u.is_department_head AS head,
  CASE WHEN u.type = 'admin' THEN '(all)' ELSE COALESCE((
    SELECT GROUP_CONCAT(DISTINCT p.code ORDER BY p.code SEPARATOR ', ')
    FROM dev_user_role ur
    JOIN dev_role r ON r.id = ur.role_id
    JOIN dev_role_permission rp ON rp.role_id = r.id
    JOIN dev_permission p ON p.id = rp.permission_id
    WHERE ur.user_id = u.id
      AND (r.department_id IS NULL OR r.department_id = u.department_id)
      AND (p.department_id IS NULL OR p.department_id = u.department_id)), '-') END AS permissions,
  CONCAT_WS(', ',
    IF(c.is_seller, 'seller', NULL), IF(c.is_driver, 'driver', NULL),
    IF(c.is_pickup_point, 'pickup_point', NULL)) AS services
FROM dev_app_user u
LEFT JOIN dev_department d ON d.id = u.department_id
LEFT JOIN dev_v_collaborator c ON c.user_id = u.id
WHERE u.email LIKE '%@amason.test'
ORDER BY u.id;

-- The route of today.
SELECT a.assignment_date, v.plate_number, u.email AS driver, r.status AS route_status,
  s.stop_order, s.type, s.status AS stop_status, s.estimated_time
FROM dev_vehicle_assignment a
JOIN dev_vehicle v ON v.id = a.vehicle_id
JOIN dev_driver dr ON dr.id = a.driver_id
JOIN dev_app_user u ON u.id = dr.user_id
JOIN dev_route r ON r.assignment_id = a.id
JOIN dev_route_stop s ON s.route_id = r.id
WHERE v.plate_number LIKE 'DEMO-%' AND a.assignment_date = @today
ORDER BY s.stop_order;

-- Products that the public store shows (sellers with an agreement in force).
SELECT COUNT(*) AS store_products
FROM dev_product p
JOIN dev_v_collaborator c ON c.id = p.collaborator_id AND c.is_seller = 1 AND c.active = 1
WHERE p.active = 1 AND p.reference LIKE 'DEMO-%';
