-- amasOn: payment target for a web order (#53, ADR 0009).
-- Apply once after 0004 and before releasing the order payment route.
-- Existing invoice and shipment payments keep their targets.
--
-- Rollback: stop order checkout and take a backup. Revert the schema only
-- if no payment references an order. Restore the original two-target CHECK
-- and drop the order foreign key, unique index and column in one ALTER.

ALTER TABLE dev_payment
  ADD COLUMN order_id INT NULL,
  ADD CONSTRAINT dev_fk_payment_order_id FOREIGN KEY (order_id) REFERENCES dev_customer_order (id),
  ADD UNIQUE KEY dev_uq_payment_order_active (order_id, active_key),
  DROP CONSTRAINT dev_payment_chk1,
  ADD CONSTRAINT dev_payment_chk1
    CHECK ((invoice_id IS NOT NULL) + (shipment_id IS NOT NULL) + (order_id IS NOT NULL) = 1);
