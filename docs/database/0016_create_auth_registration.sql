-- #283: Durable registration reservations owned by authentication.
-- Apply before enabling the JetStream registration path. Safe to run again.
-- Rollback: stop the registration workers, resolve pending rows, then drop dev_auth_registration.

CREATE TABLE IF NOT EXISTS dev_auth_registration (
    user_id INT NOT NULL PRIMARY KEY,
    request_digest BINARY(32) NOT NULL,
    status ENUM('pending', 'confirmed', 'rejected') NOT NULL DEFAULT 'pending',
    customer_id INT NULL,
    created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
    CHECK ((status = 'confirmed') = (customer_id IS NOT NULL))
);
