-- #285: local copy of management-owned catalogue products for public-api.
-- Safe to run again. The initial copy never overwrites a newer event projection.
-- Rollback: stop public-api before removing dev_store_product. The owner
-- product table remains the source of truth; take a backup before a rollback.

CREATE TABLE IF NOT EXISTS dev_store_product (
  product_id INT NOT NULL PRIMARY KEY,
  collaborator_id INT NULL,
  reference VARCHAR(40) NOT NULL,
  name VARCHAR(150) NOT NULL,
  description TEXT NULL,
  price_cents INT NULL CHECK (price_cents IS NULL OR price_cents >= 0),
  vat_rate DECIMAL(5,2) NOT NULL CHECK (vat_rate >= 0),
  stock INT NULL CHECK (stock IS NULL OR stock >= 0),
  weight_g INT NULL,
  active BOOLEAN NOT NULL,
  event_id BIGINT UNSIGNED NOT NULL,
  INDEX (collaborator_id),
  INDEX (reference)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

INSERT IGNORE INTO dev_store_product
  (product_id, collaborator_id, reference, name, description, price_cents, vat_rate, stock, weight_g, active, event_id)
SELECT id, collaborator_id, reference, name, description, price_cents, vat_rate, stock, weight_g, active, 0
FROM dev_product;
