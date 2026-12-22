-- =====================================================================
-- amasOn: companies approved to pay their shipments by invoice (#602)
--
-- Anyone can sign up as a company, and a company sends parcels through the
-- API without paying first. dev_customer.billing_approved says which ones
-- administration has approved. Nobody is approved by default, not even the
-- companies that already exist.
--
-- The column has a default, so the old code keeps working until the new one
-- is released. Run it BEFORE releasing the new code: the customer list reads
-- the column. It can run more than once.
--
-- Rollback (it loses the approvals): run the CREATE VIEW below without
-- c.billing_approved, then
--   ALTER TABLE dev_customer DROP COLUMN billing_approved;
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_customer
  ADD COLUMN IF NOT EXISTS billing_approved TINYINT(1) NOT NULL DEFAULT 0;

-- Keep all the existing view columns in the same order.
CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_customer AS
SELECT c.id, c.type, c.tax_id, c.name, c.email, c.phone, c.address,
       c.postal_code, c.city, c.latitude, c.longitude, c.billing_mode,
       c.billing_day, c.max_installments, c.user_id, c.active, c.created_at,
       c.updated_at, c.row_version, p.name AS province, c.billing_approved
FROM dev_customer c
LEFT JOIN dev_province p ON p.code = LEFT(c.postal_code, 2);

-- Result --------------------------------------------------------------
SELECT id, name, active, billing_approved
FROM dev_v_customer WHERE type = 'company' ORDER BY name;
