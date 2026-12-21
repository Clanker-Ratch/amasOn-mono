-- =====================================================================
-- amasOn: deferred store fulfilment and the shipments-api read models (#284)
--
-- ADR 0009 step 4 moves shipments to shipments-api, which may not join the
-- tables of other services:
--
--   - dev_store_order_checkout (public-api): the frozen total and shipping of
--     a web order and the finite stock it reserved until Redsys answers.
--   - dev_shipment_fulfilment (shipments-api): correlates order.placed and
--     payment.confirmed, which can arrive in any order, so a paid store
--     order creates exactly one shipment.
--   - dev_shipment_customer, dev_shipment_user, dev_shipment_collaborator,
--     dev_shipment_payment (shipments-api): the minimal copies of customers,
--     users, collaborators and payments that shipments and routes show,
--     filled from events.
--
-- The old code keeps working: the API only uses these tables when deferred
-- checkout or the shipments service is turned on (docs/deployment.md).
--
-- It can run more than once (IF NOT EXISTS). The shared service account
-- must be able to use the six tables.
--
-- Rollback, after a backup and with deferred checkout turned off and its
-- outstanding orders paid or released (it loses the data):
--   DROP TABLE dev_shipment_payment, dev_shipment_collaborator, dev_shipment_user,
--     dev_shipment_customer, dev_shipment_fulfilment, dev_store_order_checkout;
-- =====================================================================

-- USE your_database;

CREATE TABLE IF NOT EXISTS dev_store_order_checkout (
  order_id INT NOT NULL PRIMARY KEY,
  total_cents INT NOT NULL CHECK (total_cents > 0),
  shipping_cents INT NOT NULL CHECK (shipping_cents >= 0 AND shipping_cents <= total_cents),
  reserved_stock JSON NOT NULL,
  expires_at DATETIME NOT NULL,
  submitted_at DATETIME NULL,
  released_at DATETIME NULL,
  INDEX (expires_at, submitted_at, released_at),
  FOREIGN KEY (order_id) REFERENCES dev_customer_order(id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS dev_shipment_fulfilment (
  order_id INT NOT NULL PRIMARY KEY,
  order_snapshot JSON NULL,
  paid_cents INT NULL,
  shipment_id INT NULL,
  cancelled BOOLEAN NOT NULL DEFAULT FALSE,
  FOREIGN KEY (shipment_id) REFERENCES dev_shipment(id),
  CHECK (paid_cents IS NULL OR paid_cents > 0),
  CHECK (shipment_id IS NULL OR order_snapshot IS NULL),
  CHECK (NOT cancelled OR (shipment_id IS NULL AND order_snapshot IS NULL))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Service-owned read models of the minimum information used by logistics.
CREATE TABLE IF NOT EXISTS dev_shipment_customer (
  customer_id INT NOT NULL PRIMARY KEY,
  user_id INT NULL,
  name VARCHAR(150) NOT NULL,
  active BOOLEAN NOT NULL,
  event_id BIGINT UNSIGNED NOT NULL,
  INDEX (user_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS dev_shipment_user (
  user_id INT NOT NULL PRIMARY KEY,
  name VARCHAR(201) NOT NULL,
  email VARCHAR(150) NOT NULL,
  active BOOLEAN NOT NULL,
  event_id BIGINT UNSIGNED NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS dev_shipment_collaborator (
  collaborator_id INT NOT NULL PRIMARY KEY,
  user_id INT NULL,
  active BOOLEAN NOT NULL,
  driver BOOLEAN NOT NULL,
  pickup_point BOOLEAN NOT NULL,
  event_id BIGINT UNSIGNED NOT NULL,
  INDEX (user_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS dev_shipment_payment (
  shipment_id INT NOT NULL PRIMARY KEY,
  status VARCHAR(16) NOT NULL,
  method VARCHAR(16) NOT NULL,
  paid_at DATETIME NULL,
  event_id BIGINT UNSIGNED NOT NULL,
  FOREIGN KEY (shipment_id) REFERENCES dev_shipment(id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
