-- =====================================================================
-- amasOn: keep the address of an outside sender in the mail (#297)
--
-- Anyone outside may write in, with or without an account (PO, December 16),
-- but dev_message only accepts a sender with one. This script:
--
--   - Makes sender_id optional and adds sender_email. Every message has one
--     of the two, never both: the address of a registered sender is the one
--     of the account.
--   - Adds sender_email to dev_v_message, and shows that mail as external.
--
-- The existing messages do not change, and the current code keeps working.
-- It can run more than once: the second time it changes nothing.
--
-- Rollback: the mail of senders without an account does not fit in the old
-- table. Make a backup and check that this returns 0:
--
--   SELECT COUNT(*) FROM dev_message WHERE sender_id IS NULL;
--
-- Then create dev_v_message again as it is in 0000_baseline.sql, and:
--
--   ALTER TABLE dev_message
--     DROP CONSTRAINT dev_message_chk3,
--     DROP COLUMN sender_email,
--     MODIFY COLUMN sender_id INT NOT NULL;
-- =====================================================================

-- USE your_database;

ALTER TABLE dev_message
  MODIFY COLUMN sender_id INT NULL,
  ADD COLUMN IF NOT EXISTS sender_email VARCHAR(254) NULL AFTER sender_id,
  ADD CONSTRAINT IF NOT EXISTS dev_message_chk3 CHECK ((sender_id IS NULL) <> (sender_email IS NULL));

CREATE OR REPLACE SQL SECURITY INVOKER VIEW dev_v_message AS
SELECT m.id, m.sender_id, m.sender_email, m.reply_to_id, m.subject, m.body, m.status, m.sent_at, m.created_at,
  IF(m.sender_email IS NOT NULL
     OR EXISTS (SELECT 1 FROM dev_app_user u WHERE u.id = m.sender_id AND u.type = 'collaborator')
     OR EXISTS (SELECT 1 FROM dev_message_recipient r JOIN dev_app_user u ON u.id = r.user_id
                WHERE r.message_id = m.id AND u.type = 'collaborator'),
     'external', 'internal') AS type
FROM dev_message m;

-- Result: sender_id and sender_email, both with IS_NULLABLE = YES.
SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE
FROM information_schema.COLUMNS
WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'dev_message' AND COLUMN_NAME IN ('sender_id', 'sender_email');
