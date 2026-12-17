-- #292: add the cross-department permission for creating and deleting folders.
-- Safe to run again. Review role assignments separately.
-- Rollback: delete the row with code 'folders.manage' after reviewing its grants.

INSERT INTO dev_permission (code, description, department_id)
VALUES ('folders.manage', 'Create and delete folders', NULL)
ON DUPLICATE KEY UPDATE code = VALUES(code);
