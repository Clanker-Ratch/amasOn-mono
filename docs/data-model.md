# Data model

The amasOn database as the database team delivered it in the MySQL Workbench model `BaseDatosAmasonMER.mwb`: schema `amason_db`, 39 tables, all with the InnoDB engine, the `utf8mb4` character set and the `utf8mb4_unicode_ci` collation.

**The database wins.** Where this document and the shared database disagree, the database is right and this document is fixed. In the database the tables of `dev` carry the `dev_` prefix and the tables of `prod` have none ([ADR 0007](adr/0007-environments-mail-and-documents.md)). [`amason_dev_rename_prefix.sql`](database/amason_dev_rename_prefix.sql) renames the `dev` tables that still have the old uppercase `DEV_` prefix. Some tables have other names than here, such as `app_user` for `user` and `product` for `item`.

Checked against the database on December 15, 2026: `shipment`, the `v_shipment` view, `shipment_status_history`, `rate.max_weight_g`, `item.weight_g` and the `active` flag of every table that has one. The other tables still follow the delivered model and are pending the same check.

## Legend

| Mark | Meaning |
|---|---|
| PK | Primary key |
| UQ | Unique on its own (unique keys over several columns are listed under each table) |
| FK | Foreign key |
| Required: Yes | `NOT NULL` |
| Required: No | Nullable |

No foreign key sets an `ON DELETE` or `ON UPDATE` action.

## Tables

| Table | Columns | References |
|---|---|---|
| [`department`](#department) | 6 | `user` |
| [`user`](#user) | 13 | `department` |
| [`role`](#role) | 7 | `department`, `user` |
| [`permission`](#permission) | 4 | `department` |
| [`role_permission`](#role_permission) | 2 | `permission`, `role` |
| [`user_role`](#user_role) | 4 | `role`, `user` |
| [`audit_log`](#audit_log) | 9 | `user` |
| [`system_setting`](#system_setting) | 7 | `user` |
| [`customer`](#customer) | 19 | `user` |
| [`supplier`](#supplier) | 9 | — |
| [`item`](#item) | 14 | `supplier` |
| [`trusted_contact`](#trusted_contact) | 10 | `customer`, `supplier`, `user` |
| [`message`](#message) | 11 | `message`, `trusted_contact`, `user` |
| [`message_recipient`](#message_recipient) | 7 | `message`, `trusted_contact`, `user` |
| [`message_attachment`](#message_attachment) | 6 | `message` |
| [`customer_order`](#customer_order) | 13 | `customer`, `user` |
| [`order_line`](#order_line) | 6 | `customer_order`, `item` |
| [`invoice`](#invoice) | 13 | `customer`, `user` |
| [`delivery_note`](#delivery_note) | 7 | `customer_order`, `invoice` |
| [`rate`](#rate) | 11 | — |
| [`pickup_point`](#pickup_point) | 17 | `user` |
| [`shipment`](#shipment) | 32 | `customer`, `customer_order`, `pickup_point`, `rate`, `shipment`, `user` |
| [`payment`](#payment) | 13 | `invoice`, `shipment`, `user` |
| [`v_shipment`](#v_shipment) (view) | 36 | `shipment`, `shipment_status_history` |
| [`shipment_status_history`](#shipment_status_history) | 9 | `shipment`, `user` |
| [`pickup_commission`](#pickup_commission) | 8 | `pickup_point`, `shipment` |
| [`vehicle`](#vehicle) | 15 | — |
| [`driver`](#driver) | 7 | `user` |
| [`delivery`](#delivery) | 12 | `driver`, `pickup_point`, `shipment` |
| [`vehicle_assignment`](#vehicle_assignment) | 9 | `driver`, `user`, `vehicle` |
| [`route`](#route) | 11 | `driver`, `user`, `vehicle` |
| [`route_stop`](#route_stop) | 12 | `pickup_point`, `route`, `shipment` |
| [`route_incident`](#route_incident) | 16 | `driver`, `route`, `vehicle` |
| [`vehicle_position`](#vehicle_position) | 8 | `route`, `vehicle` |
| [`folder`](#folder) | 8 | `customer`, `department`, `folder`, `user` |
| [`folder_permission`](#folder_permission) | 4 | `folder`, `role` |
| [`document`](#document) | 12 | `customer_order`, `folder`, `shipment`, `user` |
| [`vehicle_maintenance`](#vehicle_maintenance) | 16 | `document`, `route_incident`, `user`, `vehicle` |
| [`claim`](#claim) | 13 | `customer`, `customer_order`, `document`, `shipment`, `user` |
| [`alert`](#alert) | 9 | `department`, `user` |

### `department`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `name` | `VARCHAR(100)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
| UQ, FK | `manager_id` | `INT` | No |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_department_name` (`name`).
- Unique key `uq_department_manager` (`manager_id`).
- Foreign key `fk_department_manager`: (`manager_id`) → `user` (`id`).

### `user`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `email` | `VARCHAR(150)` | Yes |  |  |
|  | `password_hash` | `VARCHAR(255)` | Yes |  |  |
|  | `first_name` | `VARCHAR(100)` | Yes |  |  |
|  | `last_name` | `VARCHAR(150)` | Yes |  |  |
|  | `phone` | `VARCHAR(20)` | No |  |  |
|  | `type` | `ENUM('admin', 'employee', 'collaborator', 'customer')` | Yes |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
|  | `failed_login_attempts` | `INT` | Yes | `0` |  |
|  | `locked_until` | `DATETIME` | No |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_user_email` (`email`).
- Foreign key `fk_user_department`: (`department_id`) → `department` (`id`).
- Index `fk_user_department` (`department_id`).

### `role`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(100)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
| FK | `created_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_role_dept_name` (`department_id`, `name`).
- Foreign key `fk_role_department`: (`department_id`) → `department` (`id`).
- Foreign key `fk_role_created_by`: (`created_by`) → `user` (`id`).
- Index `fk_role_created_by` (`created_by`).

### `permission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `code` | `VARCHAR(100)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |

- Unique key `uq_permission_code` (`code`).
- Foreign key `fk_permission_department`: (`department_id`) → `department` (`id`).
- Index `fk_permission_department` (`department_id`).

### `role_permission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
| PK, FK | `permission_id` | `INT` | Yes |  | [`permission`](#permission)`.id` |

- Primary key over (`role_id`, `permission_id`).
- Foreign key `fk_rp_role`: (`role_id`) → `role` (`id`).
- Foreign key `fk_rp_permission`: (`permission_id`) → `permission` (`id`).
- Index `fk_rp_permission` (`permission_id`).

### `user_role`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `user_id` | `INT` | Yes |  | [`user`](#user)`.id` |
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
| FK | `assigned_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `assigned_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |

- Primary key over (`user_id`, `role_id`).
- Foreign key `fk_ur_user`: (`user_id`) → `user` (`id`).
- Foreign key `fk_ur_role`: (`role_id`) → `role` (`id`).
- Foreign key `fk_ur_assigned_by`: (`assigned_by`) → `user` (`id`).
- Index `fk_ur_role` (`role_id`).
- Index `fk_ur_assigned_by` (`assigned_by`).

### `audit_log`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`user`](#user)`.id` |
|  | `action` | `ENUM('create', 'update', 'delete', 'read', 'login', 'failed_login', 'download')` | Yes |  |  |
|  | `target_table` | `VARCHAR(100)` | Yes |  |  |
|  | `target_record_id` | `VARCHAR(100)` | No |  |  |
|  | `ip_address` | `VARCHAR(45)` | Yes |  |  |
|  | `old_data` | `JSON` | No |  |  |
|  | `new_data` | `JSON` | No |  |  |
|  | `created_at` | `DATETIME(3)` | Yes | `CURRENT_TIMESTAMP(3)` |  |

- Foreign key `fk_audit_user`: (`user_id`) → `user` (`id`).
- Index `idx_audit_user_date` (`user_id`, `created_at`).
- Index `idx_audit_target` (`target_table`, `target_record_id`).

### `system_setting`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `setting_key` | `VARCHAR(100)` | Yes |  |  |
|  | `setting_value` | `VARCHAR(255)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
| FK | `updated_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_setting_key` (`setting_key`).
- Foreign key `fk_setting_updated_by`: (`updated_by`) → `user` (`id`).
- Index `fk_setting_updated_by` (`updated_by`).

### `customer`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('individual', 'company')` | Yes |  |  |
| UQ | `tax_id` | `VARCHAR(20)` | Yes |  |  |
|  | `name` | `VARCHAR(200)` | Yes |  |  |
|  | `email` | `VARCHAR(150)` | Yes |  |  |
|  | `phone` | `VARCHAR(20)` | Yes |  |  |
|  | `address` | `VARCHAR(255)` | Yes |  |  |
|  | `postal_code` | `VARCHAR(10)` | Yes |  |  |
|  | `city` | `VARCHAR(100)` | Yes |  |  |
|  | `province` | `VARCHAR(100)` | Yes |  |  |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `payment_mode` | `ENUM('immediate', 'monthly_fixed')` | Yes |  |  |
|  | `payment_day` | `TINYINT` | No |  |  |
|  | `max_installments` | `ENUM('1', '2', '3')` | Yes | `'1'` |  |
| UQ, FK | `user_id` | `INT` | No |  | [`user`](#user)`.id` |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_customer_tax_id` (`tax_id`).
- Unique key `uq_customer_user` (`user_id`).
- Foreign key `fk_customer_user`: (`user_id`) → `user` (`id`).
- Index `idx_customer_name` (`name`).

### `supplier`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `tax_id` | `VARCHAR(20)` | Yes |  |  |
|  | `name` | `VARCHAR(200)` | Yes |  |  |
|  | `email` | `VARCHAR(150)` | Yes |  |  |
|  | `phone` | `VARCHAR(20)` | Yes |  |  |
|  | `address` | `VARCHAR(255)` | Yes |  |  |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_supplier_tax_id` (`tax_id`).

### `item`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `reference` | `VARCHAR(50)` | Yes |  |  |
|  | `name` | `VARCHAR(200)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
|  | `is_own` | `TINYINT` | Yes |  |  |
|  | `price_cents` | `INT` | No |  |  |
|  | `vat_rate` | `DECIMAL(5,2)` | No |  |  |
|  | `stock` | `INT` | No |  |  |
|  | `min_stock` | `INT` | No |  |  |
|  | `weight_g` | `INT` | Yes |  |  |
| FK | `supplier_id` | `INT` | No |  | [`supplier`](#supplier)`.id` |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_item_reference` (`reference`).
- Foreign key `fk_item_supplier`: (`supplier_id`) → `supplier` (`id`).
- Index `fk_item_supplier` (`supplier_id`).

### `trusted_contact`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `email` | `VARCHAR(150)` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
| FK | `customer_id` | `INT` | No |  | [`customer`](#customer)`.id` |
| FK | `supplier_id` | `INT` | No |  | [`supplier`](#supplier)`.id` |
|  | `status` | `ENUM('pending', 'approved', 'rejected')` | Yes | `'pending'` |  |
| FK | `reviewed_by` | `INT` | No |  | [`user`](#user)`.id` |
|  | `reviewed_at` | `DATETIME` | No |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_trusted_contact_email` (`email`).
- Foreign key `fk_tc_customer`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_tc_supplier`: (`supplier_id`) → `supplier` (`id`).
- Foreign key `fk_tc_reviewed_by`: (`reviewed_by`) → `user` (`id`).
- Index `fk_tc_customer` (`customer_id`).
- Index `fk_tc_supplier` (`supplier_id`).
- Index `fk_tc_reviewed_by` (`reviewed_by`).

- Not used by the application: external mail goes only to registered collaborators (COM-02, decided on December 15, 2026). The database team decides whether to drop this table.

### `message`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `is_external` | `TINYINT` | Yes |  |  |
|  | `subject` | `VARCHAR(255)` | Yes |  |  |
|  | `body` | `MEDIUMTEXT` | Yes |  |  |
|  | `status` | `ENUM('draft', 'sent', 'error')` | Yes | `'draft'` |  |
|  | `sent_at` | `DATETIME` | No |  |  |
| FK | `sender_user_id` | `INT` | No |  | [`user`](#user)`.id` |
| FK | `sender_contact_id` | `INT` | No |  | [`trusted_contact`](#trusted_contact)`.id` |
| FK | `parent_message_id` | `INT` | No |  | [`message`](#message)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_msg_sender_user`: (`sender_user_id`) → `user` (`id`).
- Foreign key `fk_msg_sender_contact`: (`sender_contact_id`) → `trusted_contact` (`id`).
- Foreign key `fk_msg_parent`: (`parent_message_id`) → `message` (`id`).
- Index `fk_msg_sender_user` (`sender_user_id`).
- Index `fk_msg_sender_contact` (`sender_contact_id`).
- Index `fk_msg_parent` (`parent_message_id`).
- `sender_contact_id` is not used: external mail comes from and goes to collaborators, who are users, so `sender_user_id` covers them (COM-02).

### `message_recipient`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `message_id` | `INT` | Yes |  | [`message`](#message)`.id` |
| FK | `recipient_user_id` | `INT` | No |  | [`user`](#user)`.id` |
| FK | `recipient_contact_id` | `INT` | No |  | [`trusted_contact`](#trusted_contact)`.id` |
|  | `type` | `ENUM('to', 'cc')` | Yes |  |  |
|  | `read_at` | `DATETIME` | No |  |  |
|  | `is_archived` | `TINYINT` | Yes | `FALSE` |  |

- Foreign key `fk_mr_message`: (`message_id`) → `message` (`id`).
- Foreign key `fk_mr_user`: (`recipient_user_id`) → `user` (`id`).
- Foreign key `fk_mr_contact`: (`recipient_contact_id`) → `trusted_contact` (`id`).
- Index `fk_mr_message` (`message_id`).
- Index `fk_mr_user` (`recipient_user_id`).
- Index `fk_mr_contact` (`recipient_contact_id`).
- `recipient_contact_id` is not used: an external recipient is a collaborator, who is a user, so `recipient_user_id` covers it (COM-02).

### `message_attachment`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `message_id` | `INT` | Yes |  | [`message`](#message)`.id` |
|  | `file_name` | `VARCHAR(255)` | Yes |  |  |
|  | `file_path` | `VARCHAR(500)` | Yes |  |  |
|  | `mime_type` | `VARCHAR(100)` | Yes |  |  |
|  | `file_size` | `BIGINT` | Yes |  |  |

- Foreign key `fk_ma_message`: (`message_id`) → `message` (`id`).
- Index `fk_ma_message` (`message_id`).

### `customer_order`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `order_number` | `VARCHAR(50)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
| FK | `registered_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `order_date` | `DATETIME` | Yes |  |  |
|  | `channel` | `ENUM('phone', 'email', 'web')` | Yes |  |  |
|  | `subtotal_cents` | `INT` | Yes |  |  |
|  | `tax_cents` | `INT` | Yes |  |  |
|  | `total_cents` | `INT` | Yes |  |  |
|  | `notes` | `TEXT` | No |  |  |
|  | `status` | `ENUM('registered', 'in_logistics', 'delivered', 'cancelled', 'returned')` | Yes | `'registered'` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_order_number` (`order_number`).
- Foreign key `fk_order_customer`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_order_registered_by`: (`registered_by`) → `user` (`id`).
- Index `fk_order_customer` (`customer_id`).
- Index `fk_order_registered_by` (`registered_by`).

### `order_line`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `order_id` | `INT` | Yes |  | [`customer_order`](#customer_order)`.id` |
| FK | `item_id` | `INT` | Yes |  | [`item`](#item)`.id` |
|  | `quantity` | `INT` | Yes |  |  |
|  | `unit_price_cents` | `INT` | Yes |  |  |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes |  |  |

- Foreign key `fk_ol_order`: (`order_id`) → `customer_order` (`id`).
- Foreign key `fk_ol_item`: (`item_id`) → `item` (`id`).
- Index `fk_ol_order` (`order_id`).
- Index `fk_ol_item` (`item_id`).

### `invoice`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `invoice_number` | `VARCHAR(50)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
| FK | `created_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `issue_date` | `DATE` | Yes |  |  |
|  | `due_date` | `DATE` | Yes |  |  |
|  | `subtotal_cents` | `INT` | Yes |  |  |
|  | `tax_cents` | `INT` | Yes |  |  |
|  | `total_cents` | `INT` | Yes |  |  |
|  | `installments_count` | `TINYINT` | Yes | `1` |  |
|  | `status` | `ENUM('pending', 'paid', 'overdue', 'voided')` | Yes | `'pending'` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_invoice_number` (`invoice_number`).
- Foreign key `fk_invoice_customer`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_invoice_created_by`: (`created_by`) → `user` (`id`).
- Index `fk_invoice_customer` (`customer_id`).
- Index `fk_invoice_created_by` (`created_by`).

### `delivery_note`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `note_number` | `VARCHAR(50)` | Yes |  |  |
| UQ, FK | `order_id` | `INT` | Yes |  | [`customer_order`](#customer_order)`.id` |
|  | `delivery_date` | `DATETIME` | Yes |  |  |
| FK | `invoice_id` | `INT` | No |  | [`invoice`](#invoice)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_dn_number` (`note_number`).
- Unique key `uq_dn_order` (`order_id`).
- Foreign key `fk_dn_order`: (`order_id`) → `customer_order` (`id`).
- Foreign key `fk_dn_invoice`: (`invoice_id`) → `invoice` (`id`).
- Index `fk_dn_invoice` (`invoice_id`).

### `rate`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('letter', 'parcel')` | Yes |  |  |
|  | `name` | `VARCHAR(100)` | Yes |  |  |
|  | `max_weight_g` | `INT` | Yes |  |  |
|  | `max_length_cm` | `INT` | Yes |  |  |
|  | `max_width_cm` | `INT` | Yes |  |  |
|  | `max_height_cm` | `INT` | Yes |  |  |
|  | `price_cents` | `INT` | Yes |  |  |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

### `pickup_point`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `is_own` | `TINYINT` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `tax_id` | `VARCHAR(20)` | Yes |  |  |
|  | `phone` | `VARCHAR(20)` | Yes |  |  |
|  | `email` | `VARCHAR(150)` | Yes |  |  |
|  | `address` | `VARCHAR(255)` | Yes |  |  |
|  | `postal_code` | `VARCHAR(10)` | Yes |  |  |
|  | `city` | `VARCHAR(100)` | Yes |  |  |
|  | `latitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `longitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `schedule` | `VARCHAR(255)` | Yes |  |  |
|  | `commission_rate` | `DECIMAL(5,2)` | Yes |  |  |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
| UQ, FK | `user_id` | `INT` | No |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_pp_user` (`user_id`).
- Foreign key `fk_pp_user`: (`user_id`) → `user` (`id`).

### `shipment`

The status is not stored here: it is the last row of [`shipment_status_history`](#shipment_status_history), and [`v_shipment`](#v_shipment) exposes it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `tracking_code` | `VARCHAR(20)` | Yes |  |  |
| UQ | `qr_code` | `VARCHAR(64)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
| FK | `order_id` | `INT` | No |  | [`customer_order`](#customer_order)`.id` |
| FK | `original_shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
|  | `is_return` | `TINYINT(1)` | No |  |  |
| FK | `rate_id` | `INT` | Yes |  | [`rate`](#rate)`.id` |
|  | `sender_name` | `VARCHAR(150)` | Yes |  |  |
|  | `sender_address` | `VARCHAR(200)` | Yes |  |  |
|  | `recipient_name` | `VARCHAR(150)` | Yes |  |  |
|  | `recipient_email` | `VARCHAR(150)` | No |  |  |
|  | `recipient_phone` | `VARCHAR(20)` | No |  |  |
|  | `recipient_address` | `VARCHAR(200)` | Yes |  |  |
|  | `recipient_postal_code` | `CHAR(5)` | Yes |  |  |
|  | `recipient_city` | `VARCHAR(80)` | Yes |  |  |
|  | `destination_latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `destination_longitude` | `DECIMAL(9,6)` | No |  |  |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
|  | `sector_id` | `INT` | No |  |  |
|  | `suggested_vehicle_id` | `INT` | No |  |  |
|  | `weight_g` | `INT` | Yes |  |  |
|  | `length_cm` | `SMALLINT` | No |  |  |
|  | `width_cm` | `SMALLINT` | No |  |  |
|  | `height_cm` | `SMALLINT` | No |  |  |
|  | `amount_cents` | `INT` | Yes |  |  |
|  | `declared_value_cents` | `INT` | No |  |  |
|  | `pin_hash` | `VARCHAR(255)` | No |  |  |
| FK | `created_by` | `INT` | No |  | [`user`](#user)`.id` |
|  | `created_at` | `DATETIME` | Yes |  |  |
|  | `updated_at` | `DATETIME` | Yes |  |  |
|  | `row_version` | `INT` | Yes |  |  |

Keys and defaults beyond the columns above still follow the delivered model and are pending the check.

### `v_shipment`

A view with every column of [`shipment`](#shipment) plus its current status, taken from [`shipment_status_history`](#shipment_status_history). Read the status of a shipment from here.

| Column | Type | Required |
|---|---|---|
| `status` | `ENUM('registered', 'paid', 'in_warehouse', 'assigned', 'out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled', 'incident')` | No |
| `status_sequence` | `INT` | No |
| `status_changed_at` | `DATETIME` | No |
| `estimated_time` | `DATETIME` | No |

### `payment`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `invoice_id` | `INT` | No |  | [`invoice`](#invoice)`.id` |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
|  | `amount_cents` | `INT` | Yes |  |  |
|  | `method` | `ENUM('cash', 'card', 'redsys', 'transfer')` | Yes |  |  |
|  | `installment_number` | `TINYINT` | Yes | `1` |  |
|  | `status` | `ENUM('pending', 'collected', 'failed', 'refunded')` | Yes | `'pending'` |  |
|  | `due_date` | `DATE` | Yes |  |  |
|  | `paid_at` | `DATETIME` | No |  |  |
| FK | `registered_by` | `INT` | Yes |  | [`user`](#user)`.id` |
| UQ | `redsys_reference` | `VARCHAR(100)` | No |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_payment_redsys` (`redsys_reference`).
- Foreign key `fk_payment_invoice`: (`invoice_id`) → `invoice` (`id`).
- Foreign key `fk_payment_shipment`: (`shipment_id`) → `shipment` (`id`).
- Foreign key `fk_payment_registered_by`: (`registered_by`) → `user` (`id`).
- Index `fk_payment_invoice` (`invoice_id`).
- Index `fk_payment_shipment` (`shipment_id`).
- Index `fk_payment_registered_by` (`registered_by`).

### `shipment_status_history`

One row per status change, numbered per shipment by `sequence`. The current status of a shipment is the row with the highest `sequence`.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
|  | `sequence` | `INT` | Yes |  |  |
|  | `status` | `ENUM('registered', 'paid', 'in_warehouse', 'assigned', 'out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled', 'incident')` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`user`](#user)`.id` |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `comment` | `VARCHAR(255)` | No |  |  |
|  | `changed_at` | `DATETIME` | Yes |  |  |

### `pickup_commission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
| FK | `pickup_point_id` | `INT` | Yes |  | [`pickup_point`](#pickup_point)`.id` |
|  | `amount_cents` | `INT` | Yes |  |  |
|  | `earned_at` | `DATETIME` | Yes |  |  |
|  | `is_paid` | `TINYINT` | Yes | `FALSE` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_pc_shipment_pp` (`shipment_id`, `pickup_point_id`).
- Foreign key `fk_pc_shipment`: (`shipment_id`) → `shipment` (`id`).
- Foreign key `fk_pc_pp`: (`pickup_point_id`) → `pickup_point` (`id`).
- Index `fk_pc_pp` (`pickup_point_id`).

### `vehicle`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `license_plate` | `VARCHAR(15)` | Yes |  |  |
|  | `type` | `ENUM('motorcycle', 'van', 'truck')` | Yes |  |  |
|  | `brand` | `VARCHAR(50)` | Yes |  |  |
|  | `model` | `VARCHAR(50)` | Yes |  |  |
|  | `max_load_kg` | `INT` | Yes |  |  |
|  | `max_volume_m3` | `DECIMAL(6,2)` | Yes |  |  |
|  | `required_license` | `ENUM('A', 'B', 'C')` | Yes |  |  |
|  | `mileage` | `INT` | Yes |  |  |
|  | `itv_date` | `DATE` | Yes |  |  |
|  | `next_maintenance_date` | `DATE` | Yes |  |  |
|  | `notes` | `TEXT` | No |  |  |
|  | `status` | `ENUM('active', 'broken_down', 'in_workshop', 'decommissioned')` | Yes | `'active'` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_vehicle_plate` (`license_plate`).

### `driver`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ, FK | `user_id` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `licenses` | `SET('A', 'B', 'C')` | Yes |  |  |
|  | `is_available` | `TINYINT` | Yes | `TRUE` |  |
|  | `unavailability_reason` | `VARCHAR(255)` | No |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_driver_user` (`user_id`).
- Foreign key `fk_driver_user`: (`user_id`) → `user` (`id`).

### `delivery`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ, FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
| FK | `driver_id` | `INT` | No |  | [`driver`](#driver)`.id` |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
|  | `recipient_name` | `VARCHAR(150)` | Yes |  |  |
|  | `recipient_id_doc` | `VARCHAR(20)` | Yes |  |  |
|  | `is_id_valid` | `TINYINT` | Yes |  |  |
|  | `signature_path` | `VARCHAR(500)` | Yes |  |  |
|  | `is_pin_verified` | `TINYINT` | Yes | `FALSE` |  |
|  | `latitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `longitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `delivered_at` | `DATETIME` | Yes |  |  |

- Unique key `uq_delivery_shipment` (`shipment_id`).
- Foreign key `fk_delivery_shipment`: (`shipment_id`) → `shipment` (`id`).
- Foreign key `fk_delivery_driver`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_delivery_pp`: (`pickup_point_id`) → `pickup_point` (`id`).
- Index `fk_delivery_driver` (`driver_id`).
- Index `fk_delivery_pp` (`pickup_point_id`).

### `vehicle_assignment`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | Yes |  | [`vehicle`](#vehicle)`.id` |
| FK | `driver_id` | `INT` | Yes |  | [`driver`](#driver)`.id` |
|  | `assignment_date` | `DATE` | Yes |  |  |
|  | `origin` | `ENUM('automatic', 'manual', 'rescue')` | Yes |  |  |
|  | `status` | `ENUM('proposed', 'confirmed', 'cancelled')` | Yes | `'proposed'` |  |
| FK | `confirmed_by` | `INT` | No |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_va_vehicle`: (`vehicle_id`) → `vehicle` (`id`).
- Foreign key `fk_va_driver`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_va_confirmed_by`: (`confirmed_by`) → `user` (`id`).
- Index `fk_va_vehicle` (`vehicle_id`).
- Index `fk_va_driver` (`driver_id`).
- Index `fk_va_confirmed_by` (`confirmed_by`).

### `route`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `route_date` | `DATE` | Yes |  |  |
| FK | `vehicle_id` | `INT` | Yes |  | [`vehicle`](#vehicle)`.id` |
| FK | `driver_id` | `INT` | Yes |  | [`driver`](#driver)`.id` |
|  | `status` | `ENUM('proposed', 'confirmed', 'in_progress', 'closed')` | Yes | `'proposed'` |  |
|  | `deviation_threshold_meters` | `INT` | Yes | `2000` |  |
|  | `geojson_trace` | `JSON` | No |  |  |
| FK | `confirmed_by` | `INT` | No |  | [`user`](#user)`.id` |
|  | `confirmed_at` | `DATETIME` | No |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_route_vehicle`: (`vehicle_id`) → `vehicle` (`id`).
- Foreign key `fk_route_driver`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_route_confirmed_by`: (`confirmed_by`) → `user` (`id`).
- Index `fk_route_vehicle` (`vehicle_id`).
- Index `fk_route_driver` (`driver_id`).
- Index `fk_route_confirmed_by` (`confirmed_by`).

### `route_stop`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `route_id` | `INT` | Yes |  | [`route`](#route)`.id` |
|  | `stop_order` | `INT` | Yes |  |  |
|  | `type` | `ENUM('delivery', 'pickup', 'pickup_point_visit')` | Yes |  |  |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
|  | `estimated_time` | `DATETIME` | Yes |  |  |
|  | `actual_time` | `DATETIME` | No |  |  |
|  | `status` | `ENUM('pending', 'completed', 'cancelled', 'failed', 'reassigned')` | Yes | `'pending'` |  |
| FK | `reassigned_from_route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_rs_route_order` (`route_id`, `stop_order`).
- Foreign key `fk_rs_route`: (`route_id`) → `route` (`id`).
- Foreign key `fk_rs_shipment`: (`shipment_id`) → `shipment` (`id`).
- Foreign key `fk_rs_pp`: (`pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_rs_reassigned_from`: (`reassigned_from_route_id`) → `route` (`id`).
- Index `fk_rs_shipment` (`shipment_id`).
- Index `fk_rs_pp` (`pickup_point_id`).
- Index `fk_rs_reassigned_from` (`reassigned_from_route_id`).

### `route_incident`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | Yes |  | [`vehicle`](#vehicle)`.id` |
| FK | `driver_id` | `INT` | Yes |  | [`driver`](#driver)`.id` |
| FK | `route_id` | `INT` | Yes |  | [`route`](#route)`.id` |
|  | `type` | `ENUM('breakdown', 'flat_tire', 'accident', 'out_of_fuel', 'other')` | Yes |  |  |
|  | `origin` | `ENUM('driver', 'system', 'manager')` | Yes |  |  |
|  | `description` | `TEXT` | Yes |  |  |
|  | `latitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `longitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `status` | `ENUM('open', 'rescue_in_progress', 'resolved')` | Yes | `'open'` |  |
|  | `notified_at` | `DATETIME` | Yes |  |  |
|  | `resolved_at` | `DATETIME` | No |  |  |
| FK | `rescue_vehicle_id` | `INT` | No |  | [`vehicle`](#vehicle)`.id` |
| FK | `rescue_route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_ri_vehicle`: (`vehicle_id`) → `vehicle` (`id`).
- Foreign key `fk_ri_driver`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_ri_route`: (`route_id`) → `route` (`id`).
- Foreign key `fk_ri_rescue_vehicle`: (`rescue_vehicle_id`) → `vehicle` (`id`).
- Foreign key `fk_ri_rescue_route`: (`rescue_route_id`) → `route` (`id`).
- Index `fk_ri_vehicle` (`vehicle_id`).
- Index `fk_ri_driver` (`driver_id`).
- Index `fk_ri_route` (`route_id`).
- Index `fk_ri_rescue_vehicle` (`rescue_vehicle_id`).
- Index `fk_ri_rescue_route` (`rescue_route_id`).

### `vehicle_position`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | Yes |  | [`vehicle`](#vehicle)`.id` |
| FK | `route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `latitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `longitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `speed_kmh` | `DECIMAL(5,2)` | Yes |  |  |
|  | `is_simulated` | `TINYINT` | Yes | `FALSE` |  |
|  | `recorded_at` | `DATETIME(3)` | Yes |  |  |

- Foreign key `fk_vp_vehicle`: (`vehicle_id`) → `vehicle` (`id`).
- Foreign key `fk_vp_route`: (`route_id`) → `route` (`id`).
- Index `idx_position_vehicle_date` (`vehicle_id`, `recorded_at`).
- Index `fk_vp_route` (`route_id`).

### `folder`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `parent_folder_id` | `INT` | No |  | [`folder`](#folder)`.id` |
| FK | `department_id` | `INT` | Yes |  | [`department`](#department)`.id` |
| FK | `customer_id` | `INT` | No |  | [`customer`](#customer)`.id` |
| FK | `owner_id` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_folder_parent_name` (`parent_folder_id`, `name`).
- Foreign key `fk_folder_parent`: (`parent_folder_id`) → `folder` (`id`).
- Foreign key `fk_folder_dept`: (`department_id`) → `department` (`id`).
- Foreign key `fk_folder_customer`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_folder_owner`: (`owner_id`) → `user` (`id`).
- Index `fk_folder_dept` (`department_id`).
- Index `fk_folder_customer` (`customer_id`).
- Index `fk_folder_owner` (`owner_id`).

### `folder_permission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `folder_id` | `INT` | Yes |  | [`folder`](#folder)`.id` |
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
|  | `can_view` | `TINYINT` | Yes | `FALSE` |  |
|  | `can_edit` | `TINYINT` | Yes | `FALSE` |  |

- Primary key over (`folder_id`, `role_id`).
- Foreign key `fk_fp_folder`: (`folder_id`) → `folder` (`id`).
- Foreign key `fk_fp_role`: (`role_id`) → `role` (`id`).
- Index `fk_fp_role` (`role_id`).

### `document`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `folder_id` | `INT` | Yes |  | [`folder`](#folder)`.id` |
|  | `name` | `VARCHAR(255)` | Yes |  |  |
|  | `file_path` | `VARCHAR(500)` | Yes |  |  |
|  | `mime_type` | `VARCHAR(100)` | Yes |  |  |
|  | `file_size` | `BIGINT` | Yes |  |  |
| FK | `owner_id` | `INT` | Yes |  | [`user`](#user)`.id` |
| FK | `order_id` | `INT` | No |  | [`customer_order`](#customer_order)`.id` |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
|  | `active` | `TINYINT` | Yes | `TRUE` |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_doc_folder`: (`folder_id`) → `folder` (`id`).
- Foreign key `fk_doc_owner`: (`owner_id`) → `user` (`id`).
- Foreign key `fk_doc_order`: (`order_id`) → `customer_order` (`id`).
- Foreign key `fk_doc_shipment`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_doc_folder` (`folder_id`).
- Index `fk_doc_owner` (`owner_id`).
- Index `fk_doc_order` (`order_id`).
- Index `fk_doc_shipment` (`shipment_id`).

### `vehicle_maintenance`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | Yes |  | [`vehicle`](#vehicle)`.id` |
|  | `type` | `ENUM('inspection', 'itv', 'repair')` | Yes |  |  |
|  | `description` | `TEXT` | Yes |  |  |
|  | `workshop` | `VARCHAR(150)` | Yes |  |  |
|  | `start_date` | `DATE` | Yes |  |  |
|  | `expected_end_date` | `DATE` | No |  |  |
|  | `actual_end_date` | `DATE` | No |  |  |
|  | `mileage` | `INT` | Yes |  |  |
|  | `cost_cents` | `INT` | No |  |  |
| FK | `document_id` | `INT` | No |  | [`document`](#document)`.id` |
| FK | `incident_id` | `INT` | No |  | [`route_incident`](#route_incident)`.id` |
|  | `status` | `ENUM('scheduled', 'in_workshop', 'completed', 'cancelled')` | Yes | `'scheduled'` |  |
| FK | `registered_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_vm_vehicle`: (`vehicle_id`) → `vehicle` (`id`).
- Foreign key `fk_vm_document`: (`document_id`) → `document` (`id`).
- Foreign key `fk_vm_incident`: (`incident_id`) → `route_incident` (`id`).
- Foreign key `fk_vm_registered_by`: (`registered_by`) → `user` (`id`).
- Index `fk_vm_vehicle` (`vehicle_id`).
- Index `fk_vm_document` (`document_id`).
- Index `fk_vm_incident` (`incident_id`).
- Index `fk_vm_registered_by` (`registered_by`).

### `claim`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
| FK | `order_id` | `INT` | No |  | [`customer_order`](#customer_order)`.id` |
| FK | `registered_by` | `INT` | Yes |  | [`user`](#user)`.id` |
|  | `channel` | `ENUM('phone', 'email')` | Yes |  |  |
|  | `description` | `TEXT` | Yes |  |  |
|  | `status` | `ENUM('open', 'in_progress', 'resolved', 'rejected')` | Yes | `'open'` |  |
| FK | `document_id` | `INT` | No |  | [`document`](#document)`.id` |
|  | `opened_at` | `DATETIME` | Yes |  |  |
|  | `closed_at` | `DATETIME` | No |  |  |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_claim_customer`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_claim_shipment`: (`shipment_id`) → `shipment` (`id`).
- Foreign key `fk_claim_order`: (`order_id`) → `customer_order` (`id`).
- Foreign key `fk_claim_registered_by`: (`registered_by`) → `user` (`id`).
- Foreign key `fk_claim_document`: (`document_id`) → `document` (`id`).
- Index `fk_claim_customer` (`customer_id`).
- Index `fk_claim_shipment` (`shipment_id`).
- Index `fk_claim_order` (`order_id`).
- Index `fk_claim_registered_by` (`registered_by`).
- Index `fk_claim_document` (`document_id`).

### `alert`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('low_stock', 'unpaid', 'pending_invoice', 'route_deviation', 'invalid_id', 'cancelled_order_in_delivery', 'pending_return_pickup', 'data_modified', 'vehicle_breakdown', 'vehicle_stopped', 'upcoming_vehicle_maintenance')` | Yes |  |  |
|  | `target_table` | `VARCHAR(100)` | Yes |  |  |
|  | `target_record_id` | `INT` | Yes |  |  |
|  | `message` | `TEXT` | Yes |  |  |
|  | `is_read` | `TINYINT` | Yes | `FALSE` |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
| FK | `user_id` | `INT` | No |  | [`user`](#user)`.id` |
|  | `created_at` | `TIMESTAMP` | Yes | `CURRENT_TIMESTAMP` |  |

- Foreign key `fk_alert_department`: (`department_id`) → `department` (`id`).
- Foreign key `fk_alert_user`: (`user_id`) → `user` (`id`).
- Index `idx_alert_dept_unread` (`department_id`, `is_read`).
- Index `fk_alert_user` (`user_id`).
