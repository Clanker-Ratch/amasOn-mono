-- Provisional development tables (BD-02, #13).
--
-- Drops and recreates the dev_ tables for users, departments, roles,
-- permissions and internal mail, then loads the seed data. It only touches
-- tables with the dev_ prefix, so it is safe to run again at any time.
-- The model is described in docs/data-model.md. These tables are replaced
-- by the other team's database when it arrives (BD-03, #24).

SET NAMES utf8mb4;

DROP TABLE IF EXISTS
    dev_message_attachment,
    dev_message_recipient,
    dev_message,
    dev_trusted_contact,
    dev_user_role,
    dev_role_permission,
    dev_permission,
    dev_role,
    dev_user,
    dev_department;

CREATE TABLE dev_department (
    id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    name VARCHAR(50) NOT NULL,
    description VARCHAR(255) NULL,
    CONSTRAINT uq_dev_department_name UNIQUE (name)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_user (
    id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    email VARCHAR(150) NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    name VARCHAR(80) NOT NULL,
    surname VARCHAR(120) NULL,
    phone VARCHAR(20) NULL,
    -- service: accounts that are not people, such as the simulator.
    type ENUM('admin', 'employee', 'collaborator', 'customer', 'service') NOT NULL,
    department_id INT NULL,
    is_department_head TINYINT(1) NOT NULL DEFAULT 0,
    active TINYINT(1) NOT NULL DEFAULT 1,
    failed_attempts TINYINT NOT NULL DEFAULT 0,
    locked_until DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
    CONSTRAINT uq_dev_user_email UNIQUE (email),
    CONSTRAINT fk_dev_user_department FOREIGN KEY (department_id) REFERENCES dev_department (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_role (
    id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    name VARCHAR(60) NOT NULL,
    department_id INT NULL,
    description VARCHAR(255) NULL,
    created_by INT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT fk_dev_role_department FOREIGN KEY (department_id) REFERENCES dev_department (id),
    CONSTRAINT fk_dev_role_created_by FOREIGN KEY (created_by) REFERENCES dev_user (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_permission (
    id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    code VARCHAR(80) NOT NULL,
    description VARCHAR(255) NULL,
    department_id INT NULL,
    CONSTRAINT uq_dev_permission_code UNIQUE (code),
    CONSTRAINT fk_dev_permission_department FOREIGN KEY (department_id) REFERENCES dev_department (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_role_permission (
    role_id INT NOT NULL,
    permission_id INT NOT NULL,
    PRIMARY KEY (role_id, permission_id),
    CONSTRAINT fk_dev_role_permission_role FOREIGN KEY (role_id) REFERENCES dev_role (id) ON DELETE CASCADE,
    CONSTRAINT fk_dev_role_permission_permission FOREIGN KEY (permission_id) REFERENCES dev_permission (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_user_role (
    user_id INT NOT NULL,
    role_id INT NOT NULL,
    assigned_by INT NOT NULL,
    assigned_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, role_id),
    CONSTRAINT fk_dev_user_role_user FOREIGN KEY (user_id) REFERENCES dev_user (id) ON DELETE CASCADE,
    CONSTRAINT fk_dev_user_role_role FOREIGN KEY (role_id) REFERENCES dev_role (id) ON DELETE CASCADE,
    CONSTRAINT fk_dev_user_role_assigned_by FOREIGN KEY (assigned_by) REFERENCES dev_user (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_trusted_contact (
    id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    email VARCHAR(150) NOT NULL,
    name VARCHAR(150) NOT NULL,
    -- No foreign keys yet: dev_customer and dev_supplier are not created in
    -- this step.
    customer_id INT NULL,
    supplier_id INT NULL,
    status ENUM('requested', 'approved', 'rejected') NOT NULL DEFAULT 'requested',
    reviewed_by INT NULL,
    reviewed_at DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT uq_dev_trusted_contact_email UNIQUE (email),
    CONSTRAINT fk_dev_trusted_contact_reviewed_by FOREIGN KEY (reviewed_by) REFERENCES dev_user (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_message (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    sender_id INT NULL,
    sender_contact_id INT NULL,
    reply_to_id BIGINT NULL,
    type ENUM('internal', 'external') NOT NULL,
    subject VARCHAR(200) NOT NULL,
    body MEDIUMTEXT NOT NULL,
    status ENUM('draft', 'sent', 'error') NOT NULL DEFAULT 'draft',
    sent_at DATETIME NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT fk_dev_message_sender FOREIGN KEY (sender_id) REFERENCES dev_user (id),
    CONSTRAINT fk_dev_message_sender_contact FOREIGN KEY (sender_contact_id) REFERENCES dev_trusted_contact (id),
    CONSTRAINT fk_dev_message_reply_to FOREIGN KEY (reply_to_id) REFERENCES dev_message (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_message_recipient (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    message_id BIGINT NOT NULL,
    user_id INT NULL,
    contact_id INT NULL,
    type ENUM('to', 'cc') NOT NULL,
    read_at DATETIME NULL,
    archived TINYINT(1) NOT NULL DEFAULT 0,
    CONSTRAINT fk_dev_message_recipient_message FOREIGN KEY (message_id) REFERENCES dev_message (id) ON DELETE CASCADE,
    CONSTRAINT fk_dev_message_recipient_user FOREIGN KEY (user_id) REFERENCES dev_user (id),
    CONSTRAINT fk_dev_message_recipient_contact FOREIGN KEY (contact_id) REFERENCES dev_trusted_contact (id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE dev_message_attachment (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    message_id BIGINT NOT NULL,
    name VARCHAR(255) NOT NULL,
    file_path VARCHAR(255) NOT NULL,
    mime_type VARCHAR(100) NOT NULL,
    size_bytes BIGINT NOT NULL,
    CONSTRAINT fk_dev_message_attachment_message FOREIGN KEY (message_id) REFERENCES dev_message (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Seed data: the six departments of the specification and one user per
-- department, who is its head. The password hash is not a valid Argon2
-- hash on purpose, so nobody can log in with these accounts until the login
-- (USR-01, #14) defines how development passwords are set.

INSERT INTO dev_department (id, name, description) VALUES
    (1, 'purchasing', 'Purchasing'),
    (2, 'sales', 'Sales'),
    (3, 'accounting', 'Accounting'),
    (4, 'administration', 'Administration'),
    (5, 'logistics', 'Logistics'),
    (6, 'delivery', 'Delivery');

INSERT INTO dev_user (id, email, password_hash, name, surname, type, department_id, is_department_head) VALUES
    (1, 'purchasing@amason.test', '!', 'Paula', 'Purchasing', 'employee', 1, 1),
    (2, 'sales@amason.test', '!', 'Sergio', 'Sales', 'employee', 2, 1),
    (3, 'accounting@amason.test', '!', 'Ana', 'Accounting', 'employee', 3, 1),
    (4, 'administration@amason.test', '!', 'Alberto', 'Administration', 'employee', 4, 1),
    (5, 'logistics@amason.test', '!', 'Lucia', 'Logistics', 'employee', 5, 1),
    (6, 'delivery@amason.test', '!', 'Diego', 'Delivery', 'employee', 6, 1);
