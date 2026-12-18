-- =====================================================================
-- amasOn: reception of a prepaid parcel at a pickup point (#243)
--
-- A pickup point receives a prepaid parcel, measures its weight and volume
-- and, if they differ from the quote, the price is recalculated and the
-- customer decides whether to continue (docs/specification.md, "Pickup point
-- view"). The measures and the decision are not a property of the shipment
-- as quoted, so they live in a table of their own: one row per received
-- shipment, and dev_shipment does not change (the old code keeps working).
--
--   - received_at / received_by / pickup_point_id: the parcel reached the
--     point. Without a row, a paid prepaid shipment is still "awaiting
--     drop-off".
--   - measured_*: what the point measured, next to the quoted weight_g and
--     length/width/height of dev_shipment.
--   - recalculated_amount_cents: the new price, only when it differs.
--   - customer_decision: NULL when the price did not change, 'pending' while
--     the customer has not answered, then 'accepted' or 'rejected'. The
--     payment of the difference is a second instalment of dev_payment with
--     shipment_id and installment_number 2 (nothing to change there).
--
-- It can run more than once (IF NOT EXISTS).
--
-- Rollback, after a backup (it loses the data):
--   DROP TABLE dev_shipment_reception;
-- =====================================================================

-- USE your_database;

CREATE TABLE IF NOT EXISTS dev_shipment_reception (
  shipment_id INT NOT NULL,
  pickup_point_id INT NOT NULL,
  received_by INT NULL,
  received_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  measured_weight_g INT NOT NULL,
  measured_length_cm SMALLINT NULL,
  measured_width_cm SMALLINT NULL,
  measured_height_cm SMALLINT NULL,
  recalculated_amount_cents INT NULL,
  customer_decision ENUM('pending', 'accepted', 'rejected') NULL,
  decided_at DATETIME NULL,
  PRIMARY KEY (shipment_id),
  CONSTRAINT dev_fk_shipment_reception_shipment_id FOREIGN KEY (shipment_id)
    REFERENCES dev_shipment (id),
  CONSTRAINT dev_fk_shipment_reception_pickup_point_id FOREIGN KEY (pickup_point_id)
    REFERENCES dev_pickup_point (id),
  CONSTRAINT dev_fk_shipment_reception_received_by FOREIGN KEY (received_by)
    REFERENCES dev_app_user (id) ON DELETE SET NULL,
  CONSTRAINT dev_shipment_reception_chk1 CHECK (measured_weight_g > 0),
  CONSTRAINT dev_shipment_reception_chk2 CHECK (
    (measured_length_cm IS NULL OR measured_length_cm > 0)
    AND (measured_width_cm IS NULL OR measured_width_cm > 0)
    AND (measured_height_cm IS NULL OR measured_height_cm > 0)),
  CONSTRAINT dev_shipment_reception_chk3 CHECK (
    recalculated_amount_cents IS NULL OR recalculated_amount_cents >= 0),
  -- A decision only exists when there is a new price, and a closed one has a date.
  CONSTRAINT dev_shipment_reception_chk4 CHECK (
    (recalculated_amount_cents IS NULL) = (customer_decision IS NULL)),
  CONSTRAINT dev_shipment_reception_chk5 CHECK (
    (customer_decision IN ('accepted', 'rejected')) = (decided_at IS NOT NULL))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE INDEX IF NOT EXISTS dev_fk_shipment_reception_pickup_point_id
  ON dev_shipment_reception (pickup_point_id);
CREATE INDEX IF NOT EXISTS dev_fk_shipment_reception_received_by
  ON dev_shipment_reception (received_by);
