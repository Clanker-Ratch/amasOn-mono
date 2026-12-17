-- =====================================================================
-- amasOn: names and descriptions of the products by language (#297, ADR 0009)
--
-- The public web is in Spanish and English. dev_product_translation has one
-- row for each product and language. If a product has none in a language, the
-- API shows the Spanish text.
--
-- It does not use dev_language, which belongs to the Android app (ADR 0009).
-- A third language needs a script that adds it to the ENUM.
--
-- It can run more than once: the second time it changes nothing. If the API
-- uses its own account, run amason_dev_app_privileges.sql again afterwards:
-- until then that account cannot use the new table.
--
-- Rollback: it loses the translations. Make a backup first, and:
--
--   DROP TABLE dev_product_translation;
-- =====================================================================

-- USE your_database;

CREATE TABLE IF NOT EXISTS dev_product_translation (
  product_id INT NOT NULL,
  language ENUM('es', 'en') NOT NULL,
  name VARCHAR(150) NOT NULL,
  description TEXT NULL,
  PRIMARY KEY (product_id, language),
  CONSTRAINT dev_fk_product_translation_product_id FOREIGN KEY (product_id)
    REFERENCES dev_product (id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

-- Result: four columns.
SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_product_translation'
ORDER BY ORDINAL_POSITION;
