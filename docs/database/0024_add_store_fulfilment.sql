-- Back up the database before applying. The shared service account must access both new tables.
-- Disable deferred checkout and drain its outstanding orders before rollback.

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
