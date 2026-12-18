-- =====================================================================
-- amasOn: order states approved by the PO (#429)
--
-- The PO approved these order states on 2026-12-17 (docs/specification.md,
-- "Requirements pending PO approval"): in preparation, prepared, shipped, out
-- for delivery, received and problem. This script adds them to
-- dev_customer_order.status. The current states stay, and stay first, so the
-- existing rows and the API keep working: the API moves to the new states in
-- its own issue, and only then can the old ones go, in another script.
--
-- Several packages per order need no change: dev_shipment.order_id has no
-- unique key, so an order can already have several shipments.
--
-- It can run more than once: it always leaves the column the same.
--
-- Rollback: only while no order uses a new state. Check with
--   SELECT status, COUNT(*) FROM dev_customer_order GROUP BY status;
-- and then run
--   ALTER TABLE dev_customer_order MODIFY COLUMN status
--     ENUM('registered','in_logistics','delivered','cancelled','returned')
--     NOT NULL DEFAULT 'registered';
-- =====================================================================

ALTER TABLE dev_customer_order MODIFY COLUMN status
  ENUM('registered','in_logistics','delivered','cancelled','returned',
       'in_preparation','prepared','shipped','out_for_delivery','received','problem')
  NOT NULL DEFAULT 'registered';
