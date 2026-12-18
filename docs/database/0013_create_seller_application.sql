-- =====================================================================
-- amasOn: seller applications (#429)
--
-- A customer can apply to sell in the marketplace, and administration
-- validates the collaborator before negotiating an agreement
-- (docs/specification.md, "Marketplace and collaborators"). The specification
-- leaves the table to the database team. It is a table of its own, not a
-- third service of dev_logistics_application, because each area has its own
-- tables and the two admissions are decided by different departments.
--
-- open_key allows one pending or approved application for each collaborator,
-- as dev_logistics_application does for each service. A rejected one can be
-- followed by a new application. Once approved, what the seller may do is
-- decided by its agreement (dev_sales_agreement), not by this table.
--
-- It can run more than once (IF NOT EXISTS).
--
-- Rollback: DROP TABLE dev_seller_application; it loses the applications,
-- so take a backup first.
-- =====================================================================

CREATE TABLE IF NOT EXISTS dev_seller_application (
  id INT NOT NULL AUTO_INCREMENT,
  collaborator_id INT NOT NULL,
  status ENUM('pending','approved','rejected') NOT NULL DEFAULT 'pending',
  requested_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  reviewed_by INT NULL,
  reviewed_at DATETIME NULL,
  reason VARCHAR(255) NULL,
  open_key TINYINT GENERATED ALWAYS AS (IF(status IN ('pending','approved'),1,NULL)) VIRTUAL,
  row_version INT NOT NULL DEFAULT 0,
  PRIMARY KEY (id),
  UNIQUE KEY dev_uq_seller_application_open (collaborator_id, open_key),
  KEY dev_idx_seller_application_status (status, requested_at),
  KEY dev_fk_seller_application_reviewed_by (reviewed_by),
  CONSTRAINT dev_fk_seller_application_collaborator_id FOREIGN KEY (collaborator_id) REFERENCES dev_collaborator (id),
  CONSTRAINT dev_fk_seller_application_reviewed_by FOREIGN KEY (reviewed_by) REFERENCES dev_app_user (id),
  CONSTRAINT dev_seller_application_chk1 CHECK (status = 'pending' = (reviewed_by IS NULL) AND status = 'pending' = (reviewed_at IS NULL)),
  CONSTRAINT dev_seller_application_chk2 CHECK (status <> 'rejected' OR reason IS NOT NULL)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
