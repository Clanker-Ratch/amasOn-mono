-- =====================================================================
-- amasOn: separate shipment collection and delivery, product size (#587)
--
-- The demo needs a collection address or a drop-off pickup point, separately
-- from the delivery point, and parcel dimensions from the products. The new
-- fields are optional or have a default so current API inserts keep working.
--
-- Copy the drop-off point of legacy prepaid parcels. A reception is the most
-- reliable evidence, followed by a first Redsys payment linked to a non-order
-- parcel (including pending or declined payments). Ordinary delivery points
-- and order shipments are not backfilled. Preserve historical timestamps.
--
-- The deployed API still reads and writes pickup_point_id as the prepaid
-- drop-off point. Keep that legacy reference until #588 switches those reads
-- and writes to drop_off_pickup_point_id. At that cutover, rerun the backfill
-- before the new API is released, then clear the redundant pickup_point_id
-- on legacy prepaid parcels that have no separate delivery point. Coordinate
-- the cutover through the reviewed DB scripts; do not clear a real delivery
-- point or reset point numbering. The old composite unique key stays in place
-- until the API's numbering rules for two different points are established.
--
-- This additive script can run more than once, before the #588 cutover. It
-- preserves an existing explicit drop-off, collection flag and dimensions.
-- Rollback: restore the backup taken immediately before this migration. New
-- collection, address and dimension data must not be discarded piecemeal.
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_shipment
  ADD COLUMN IF NOT EXISTS drop_off_pickup_point_id INT NULL,
  ADD COLUMN IF NOT EXISTS collect_at_sender TINYINT(1) NOT NULL DEFAULT 0,
  ADD COLUMN IF NOT EXISTS sender_postal_code CHAR(5) NULL,
  ADD COLUMN IF NOT EXISTS sender_city VARCHAR(80) NULL,
  ADD COLUMN IF NOT EXISTS sender_latitude DECIMAL(9,6) NULL,
  ADD COLUMN IF NOT EXISTS sender_longitude DECIMAL(9,6) NULL,
  ADD CONSTRAINT dev_fk_shipment_drop_off_point FOREIGN KEY IF NOT EXISTS
    (drop_off_pickup_point_id) REFERENCES dev_pickup_point(id),
  ADD CONSTRAINT IF NOT EXISTS dev_shipment_collection_chk
    CHECK (collect_at_sender IN (0,1) AND (collect_at_sender=0 OR drop_off_pickup_point_id IS NULL)),
  ADD CONSTRAINT IF NOT EXISTS dev_shipment_sender_postcode_chk
    CHECK (sender_postal_code IS NULL OR sender_postal_code REGEXP '^[0-9]{5}$'),
  ADD CONSTRAINT IF NOT EXISTS dev_shipment_sender_coordinates_chk
    CHECK ((sender_latitude IS NULL AND sender_longitude IS NULL) OR
      (sender_latitude IS NOT NULL AND sender_longitude IS NOT NULL AND
       sender_latitude BETWEEN -90 AND 90 AND sender_longitude BETWEEN -180 AND 180));

UPDATE dev_shipment s
LEFT JOIN dev_shipment_reception r ON r.shipment_id = s.id
SET s.drop_off_pickup_point_id = COALESCE(r.pickup_point_id, s.pickup_point_id),
    s.updated_at = s.updated_at
WHERE s.drop_off_pickup_point_id IS NULL
  AND s.collect_at_sender = 0
  AND s.order_id IS NULL AND s.original_shipment_id IS NULL
  AND (r.shipment_id IS NOT NULL OR
       (s.pickup_point_id IS NOT NULL AND EXISTS (
         SELECT 1 FROM dev_payment p
         WHERE p.shipment_id = s.id AND p.method = 'redsys' AND p.installment_number = 1
       )));

ALTER TABLE dev_product
  ADD COLUMN IF NOT EXISTS length_cm SMALLINT NULL,
  ADD COLUMN IF NOT EXISTS width_cm SMALLINT NULL,
  ADD COLUMN IF NOT EXISTS height_cm SMALLINT NULL,
  ADD CONSTRAINT IF NOT EXISTS dev_product_dimensions_chk
    CHECK ((length_cm IS NULL OR length_cm > 0) AND
           (width_cm IS NULL OR width_cm > 0) AND
           (height_cm IS NULL OR height_cm > 0));

-- Keep all pre-existing view columns in the same order. point_number is
-- included here as well, since 0024 added it to the table after the baseline.
CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_shipment AS
SELECT s.id, s.tracking_code, s.qr_code, s.customer_id, s.order_id,
       s.original_shipment_id, s.is_return, s.rate_id, s.sender_name, s.sender_address,
       s.recipient_name, s.recipient_email, s.recipient_phone, s.recipient_address,
       s.recipient_postal_code, s.recipient_city, s.destination_latitude,
       s.destination_longitude, s.pickup_point_id, s.sector_id, s.suggested_vehicle_id,
       s.weight_g, s.length_cm, s.width_cm, s.height_cm, s.amount_cents,
       s.declared_value_cents, s.pin_hash, s.created_by, s.created_at, s.updated_at,
       s.row_version, h.status, h.sequence AS status_sequence, h.changed_at AS status_changed_at,
       (SELECT t.estimated_time FROM dev_route_stop t
        WHERE t.shipment_id = s.id AND t.status <> 'reassigned'
        ORDER BY t.id DESC LIMIT 1) AS estimated_time,
       s.point_number, s.drop_off_pickup_point_id, s.collect_at_sender,
       s.sender_postal_code, s.sender_city, s.sender_latitude, s.sender_longitude
FROM dev_shipment s
LEFT JOIN dev_shipment_status_history h
  ON h.shipment_id = s.id AND h.sequence = (
    SELECT MAX(x.sequence) FROM dev_shipment_status_history x WHERE x.shipment_id = s.id
  );
