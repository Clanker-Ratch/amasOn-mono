# Data model

The database of amasOn: 61 tables, 17 views and 26 triggers on the shared MariaDB server. Every table uses the InnoDB engine, the `utf8mb4` character set and the `utf8mb4_unicode_ci` collation.

**The database wins.** Where this document and the shared database disagree, the database is right and this document is fixed. The columns of 46 tables were checked against the database on December 15, 2026. On December 16, 2026 an analysis of the database (structure and data, read only) found that 14 tables were missing here, that `trusted_contact` no longer exists and that 8 tables have outdated fields. That analysis does not list the exact columns, so none have been written from it: see [Pending confirmation](#pending-confirmation).

**Prefix.** In the database the tables and views of `dev` carry the `dev_` prefix and those of `prod` have none ([ADR 0007](adr/0007-environments-mail-and-documents.md)). Keys, checks and triggers carry it too. This document leaves it out. The API writes `{prefix}` in its queries and takes the value from `DB_TABLE_PREFIX`. [`amason_dev_rename_prefix.sql`](database/amason_dev_rename_prefix.sql) renames the `dev` tables that still have the old uppercase `DEV_` prefix.

**Names.** The database team delivered the first model in MySQL Workbench (`BaseDatosAmasonMER.mwb`, schema `amason_db`). The database was then normalised, so data that other data gives is not stored: the views expose it. These tables have another name than in that model:

| Delivered model | Database |
|---|---|
| `claim` | [`complaint`](#complaint) |
| `item` | [`product`](#product) |
| `pickup_commission` | [`commission`](#commission) |
| `route_incident` | [`vehicle_incident`](#vehicle_incident) |
| `shipment_history` | [`shipment_status_history`](#shipment_status_history) |
| `system_setting` | [`setting`](#setting) |
| `user` | [`app_user`](#app_user) |

**Simultaneous edits.** Several tables have a `row_version` column for detecting that somebody else changed a record. The API does not use it yet.

## Legend

| Mark | Meaning |
|---|---|
| PK | Primary key |
| UQ | Unique on its own (unique keys over several columns are listed under each table) |
| FK | Foreign key (those over several columns are listed under each table) |
| Required: Yes | `NOT NULL` |
| Required: No | Nullable |

Deleting a row that others reference is rejected, unless the foreign key says *on delete: set null* or *on delete: cascade*. No foreign key sets an `ON UPDATE` action.

## Tables and views

| Table | Columns | References |
|---|---|---|
| [`department`](#department) | 3 | — |
| [`app_user`](#app_user) | 14 | `department` |
| [`role`](#role) | 6 | `app_user`, `department` |
| [`permission`](#permission) | 4 | `department` |
| [`role_permission`](#role_permission) | 2 | `permission`, `role` |
| [`user_role`](#user_role) | 4 | `app_user`, `role` |
| [`audit_log`](#audit_log) | 9 | `app_user` |
| [`activity_log`](#activity_log) | 7 | `app_user` |
| [`event`](#event) | 5 | — |
| [`setting`](#setting) | 5 | `app_user` |
| [`province`](#province) | 2 | — |
| [`customer`](#customer) | 19 | `app_user` |
| [`v_customer`](#v_customer) (view) | 20 | `customer` |
| [`supplier`](#supplier) | 10 | — |
| [`product`](#product) † | 15 | `supplier` |
| [`message`](#message) † | 9 | `app_user`, `message` |
| [`v_message`](#v_message) (view) | 10 | `message` |
| [`message_recipient`](#message_recipient) † | 7 | `app_user`, `message` |
| [`message_attachment`](#message_attachment) | 6 | `message` |
| [`customer_order`](#customer_order) † | 11 | `app_user`, `customer` |
| [`v_customer_order`](#v_customer_order) (view) | 14 | `customer_order` |
| [`order_line`](#order_line) † | 6 | `customer_order`, `product` |
| [`invoice`](#invoice) | 12 | `app_user`, `customer` |
| [`v_invoice`](#v_invoice) (view) | 13 | `invoice` |
| [`delivery_note`](#delivery_note) | 6 | `customer_order`, `invoice` |
| [`rate`](#rate) | 11 | — |
| [`pickup_point`](#pickup_point) † | 17 | `app_user` |
| [`pickup_point_hours`](#pickup_point_hours) | 4 | `pickup_point` |
| [`warehouse`](#warehouse) | 8 | — |
| [`warehouse_sector`](#warehouse_sector) | 6 | `warehouse` |
| [`shipment`](#shipment) | 32 | `app_user`, `customer`, `customer_order`, `pickup_point`, `rate`, `shipment`, `vehicle`, `warehouse_sector` |
| [`v_shipment`](#v_shipment) (view) | 36 | `shipment` |
| [`shipment_status_history`](#shipment_status_history) | 9 | `app_user`, `shipment` |
| [`payment`](#payment) | 12 | `app_user`, `invoice`, `shipment` |
| [`commission`](#commission) | 6 | `pickup_point`, `shipment` |
| [`vehicle_type`](#vehicle_type) | 2 | — |
| [`vehicle_model`](#vehicle_model) | 3 | — |
| [`vehicle`](#vehicle) | 12 | `vehicle_model`, `vehicle_type` |
| [`v_vehicle`](#v_vehicle) (view) | 15 | `vehicle` |
| [`driver`](#driver) | 5 | `app_user` |
| [`driver_license`](#driver_license) | 2 | `driver` |
| [`vehicle_assignment`](#vehicle_assignment) | 10 | `app_user`, `driver`, `vehicle` |
| [`route`](#route) | 11 | `app_user`, `vehicle_assignment` |
| [`v_route`](#v_route) (view) | 14 | `route` |
| [`route_stop`](#route_stop) | 12 | `pickup_point`, `route`, `shipment` |
| [`delivery`](#delivery) † | 12 | `driver`, `pickup_point`, `shipment` |
| [`vehicle_incident`](#vehicle_incident) | 14 | `driver`, `route`, `vehicle` |
| [`v_vehicle_incident`](#v_vehicle_incident) (view) | 15 | `vehicle_incident` |
| [`vehicle_position`](#vehicle_position) | 8 | `route`, `vehicle` |
| [`v_vehicle_position`](#v_vehicle_position) (view) | 8 | `vehicle_position` |
| [`vehicle_maintenance`](#vehicle_maintenance) | 16 | `app_user`, `document`, `vehicle`, `vehicle_incident` |
| [`v_vehicle_maintenance`](#v_vehicle_maintenance) (view) | 16 | `vehicle_maintenance` |
| [`folder`](#folder) | 7 | `app_user`, `customer`, `department`, `folder` |
| [`folder_permission`](#folder_permission) | 3 | `folder`, `role` |
| [`document`](#document) | 12 | `app_user`, `customer_order`, `folder`, `shipment` |
| [`complaint`](#complaint) | 12 | `app_user`, `customer`, `customer_order`, `document`, `shipment` |
| [`alert`](#alert) † | 9 | `app_user`, `department` |
| [`collaborator`](#collaborator) ‡ | ? | ? |
| [`logistics_application`](#logistics_application) ‡ | ? | ? |
| [`sales_agreement`](#sales_agreement) ‡ | ? | ? |
| [`sales_negotiation_step`](#sales_negotiation_step) ‡ | ? | ? |
| [`seller_payout`](#seller_payout) ‡ | ? | ? |
| [`language`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`screen`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`text`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`text_translation`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`image`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`image_file`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`image_translation`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`manual_section`](#tables-of-the-android-app) ‡ § | ? | ? |
| [`manual_block`](#tables-of-the-android-app) ‡ § | ? | ? |

† Columns pending confirmation: the table exists but its fields are outdated here.
‡ Table missing from the previous version of this document: columns pending confirmation.
§ Owned by the Android app, not by the API.

### `department`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `name` | `VARCHAR(50)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |

- Unique key `uq_department_name` (`name`).

### `app_user`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `email` | `VARCHAR(150)` | Yes |  |  |
|  | `password_hash` | `VARCHAR(255)` | Yes |  |  |
|  | `name` | `VARCHAR(80)` | Yes |  |  |
|  | `last_name` | `VARCHAR(120)` | No |  |  |
|  | `phone` | `VARCHAR(20)` | No |  |  |
|  | `type` | `ENUM('admin', 'employee', 'collaborator', 'customer', 'service')` | Yes |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `is_department_head` | `TINYINT(1)` | Yes | `0` |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `failed_attempts` | `TINYINT` | Yes | `0` |  |
|  | `locked_until` | `DATETIME` | No |  |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Unique key `uq_app_user_email` (`email`).
- Foreign key `fk_app_user_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Index `fk_app_user_department_id` (`department_id`).

### `role`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(60)` | Yes |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `description` | `VARCHAR(255)` | No |  |  |
| FK | `created_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Unique key `uq_role_department_name` (`department_id`, `name`).
- Foreign key `fk_role_created_by`: (`created_by`) → `app_user` (`id`).
- Foreign key `fk_role_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Index `fk_role_created_by` (`created_by`).

### `permission`

A permission with a department only works for the employees of that department. One without a department works for any role that grants it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `code` | `VARCHAR(80)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |

- Unique key `uq_permission_code` (`code`).
- Foreign key `fk_permission_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Index `fk_permission_department_id` (`department_id`).

### `role_permission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
| PK, FK | `permission_id` | `INT` | Yes |  | [`permission`](#permission)`.id` |

- Primary key over (`role_id`, `permission_id`).
- Foreign key `fk_role_permission_permission_id`: (`permission_id`) → `permission` (`id`), on delete: cascade.
- Foreign key `fk_role_permission_role_id`: (`role_id`) → `role` (`id`), on delete: cascade.
- Index `fk_role_permission_permission_id` (`permission_id`).

### `user_role`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `user_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
| FK | `assigned_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `assigned_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Primary key over (`user_id`, `role_id`).
- Foreign key `fk_user_role_assigned_by`: (`assigned_by`) → `app_user` (`id`).
- Foreign key `fk_user_role_role_id`: (`role_id`) → `role` (`id`), on delete: cascade.
- Foreign key `fk_user_role_user_id`: (`user_id`) → `app_user` (`id`), on delete: cascade.
- Index `fk_user_role_assigned_by` (`assigned_by`).
- Index `fk_user_role_role_id` (`role_id`).

### `audit_log`

Rows are only inserted. The account of the API must not have `UPDATE` or `DELETE` here (see [Database account](deployment.md#database-account)).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `action` | `ENUM('create', 'update', 'delete', 'read', 'login', 'login_failed', 'download')` | Yes |  |  |
|  | `entity` | `VARCHAR(50)` | Yes |  |  |
|  | `entity_id` | `BIGINT` | No |  |  |
|  | `ip` | `VARCHAR(45)` | No |  |  |
|  | `data_before` | `LONGTEXT` | No |  |  |
|  | `data_after` | `LONGTEXT` | No |  |  |
|  | `occurred_at` | `DATETIME(3)` | Yes | `CURRENT_TIMESTAMP(3)` |  |

- Foreign key `fk_audit_log_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `idx_audit_log_entity` (`entity`, `entity_id`).
- Index `idx_audit_log_user_time` (`user_id`, `occurred_at`).
- `data_after` must be valid JSON.
- `data_before` must be valid JSON.

### `activity_log`

The superadmin's log of processes started and abandoned and of failed procedures, for employees and administrators. Customers are never stored. Rows are only inserted: the account of the API must not have `UPDATE` or `DELETE` here. Created by [`0001_create_activity_log.sql`](database/0001_create_activity_log.sql).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `user_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `kind` | `ENUM('started', 'abandoned', 'failed')` | Yes |  |  |
|  | `block` | `VARCHAR(50)` | Yes |  |  |
|  | `process` | `VARCHAR(100)` | Yes |  |  |
|  | `detail` | `VARCHAR(255)` | No |  |  |
|  | `occurred_at` | `DATETIME(3)` | Yes | `CURRENT_TIMESTAMP(3)` |  |

- Foreign key `fk_activity_log_user_id`: (`user_id`) → `app_user` (`id`).
- Index `idx_activity_log_user_time` (`user_id`, `occurred_at`).
- Index `idx_activity_log_block_time` (`block`, `occurred_at`).
- Index `idx_activity_log_time` (`occurred_at`).

### `event`

The log of domain events ([ADR 0005](adr/0005-domain-event-bus.md)). The API does not write it yet: it keeps the events in memory.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `VARCHAR(64)` | Yes |  |  |
|  | `data` | `LONGTEXT` | Yes |  |  |
|  | `actor` | `VARCHAR(150)` | No |  |  |
|  | `occurred_at` | `DATETIME(3)` | Yes |  |  |

- Index `idx_event_type_time` (`type`, `occurred_at`).
- `data` must be valid JSON.

### `setting`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `setting_key` | `VARCHAR(80)` | Yes |  |  |
|  | `setting_value` | `VARCHAR(500)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |
| FK | `updated_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_setting_updated_by`: (`updated_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_setting_updated_by` (`updated_by`).

### `province`

The code is the first two digits of a Spanish postal code.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `code` | `CHAR(2)` | Yes |  |  |
| UQ | `name` | `VARCHAR(80)` | Yes |  |  |

- Unique key `uq_province_name` (`name`).

### `customer`

The province is not stored: [`v_customer`](#v_customer) works it out from the postal code.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('individual', 'company')` | Yes |  |  |
| UQ | `tax_id` | `VARCHAR(15)` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `email` | `VARCHAR(150)` | No |  |  |
|  | `phone` | `VARCHAR(20)` | No |  |  |
|  | `address` | `VARCHAR(200)` | No |  |  |
|  | `postal_code` | `CHAR(5)` | No |  |  |
|  | `city` | `VARCHAR(80)` | No |  |  |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `billing_mode` | `ENUM('immediate', 'fixed_date')` | Yes | `'immediate'` |  |
|  | `billing_day` | `TINYINT` | No |  |  |
|  | `max_installments` | `TINYINT` | Yes | `1` |  |
| UQ, FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_customer_tax_id` (`tax_id`).
- Unique key `uq_customer_user_id` (`user_id`).
- Foreign key `fk_customer_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `idx_customer_name` (`name`).
- Check `customer_chk1`: `billing_day is null or billing_day between 1 and 31`.
- Check `customer_chk2`: `max_installments between 1 and 3`.

### `v_customer`

A view with every column of [`customer`](#customer) plus the province of its postal code.

| Extra column | Type | Required |
|---|---|---|
| `province` | `VARCHAR(80)` | No |

### `supplier`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `tax_id` | `VARCHAR(15)` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `email` | `VARCHAR(150)` | No |  |  |
|  | `phone` | `VARCHAR(20)` | No |  |  |
|  | `address` | `VARCHAR(200)` | No |  |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_supplier_tax_id` (`tax_id`).

### `product`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `supplier_id` | `INT` | No |  | [`supplier`](#supplier)`.id` |
| UQ | `reference` | `VARCHAR(40)` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
|  | `is_own` | `TINYINT(1)` | Yes | `0` |  |
|  | `price_cents` | `INT` | No |  |  |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes | `21.00` |  |
|  | `weight_g` | `INT` | No |  |  |
|  | `stock` | `INT` | No |  |  |
|  | `min_stock` | `INT` | No |  |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_product_reference` (`reference`).
- Foreign key `fk_product_supplier_id`: (`supplier_id`) → `supplier` (`id`), on delete: set null.
- Index `fk_product_supplier_id` (`supplier_id`).
- Check `product_chk1`: `price_cents is null or price_cents >= 0`.
- Check `product_chk2`: `vat_rate >= 0`.
- Check `product_chk3`: `stock is null or stock >= 0`.
- Check `product_chk4`: `min_stock is null or min_stock >= 0`.

### `message`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

Whether a message is internal or external is not stored: [`v_message`](#v_message) exposes it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `sender_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `sender_contact_id` | `INT` | No |  |  |
| FK | `reply_to_id` | `BIGINT` | No |  | [`message`](#message)`.id` |
|  | `subject` | `VARCHAR(200)` | Yes |  |  |
|  | `body` | `MEDIUMTEXT` | Yes |  |  |
|  | `status` | `ENUM('draft', 'sent', 'error')` | Yes | `'draft'` |  |
|  | `sent_at` | `DATETIME` | No |  |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Foreign key `fk_message_reply_to_id`: (`reply_to_id`) → `message` (`id`), on delete: set null.
- Foreign key `fk_message_sender_id`: (`sender_id`) → `app_user` (`id`).
- Index `fk_message_reply_to_id` (`reply_to_id`).
- Index `fk_message_sender_id` (`sender_id`).
- Check `message_chk1`: `sender_id is null <> (sender_contact_id is null)`.
- `sender_contact_id` is not used: external mail comes from and goes to collaborators, who are users, so `sender_id` covers them (COM-02).
- **Gap, not yet in the table:** since the PO decision of December 16, mail may come in from anyone, and a sender without an account has no `app_user` row . `message` has nowhere to keep that sender's address, and `message_chk1` refuses a row with neither sender column. The API keeps mail in memory for now and stores such a message with no sender id. Proposal for the database team: a nullable `sender_email VARCHAR(254)`, required when `sender_id` is null, and `message_chk1` changed to `sender_id is not null or sender_email is not null`.

### `v_message`

A view with every column of [`message`](#message) plus its type: `external` if the sender or a recipient is an outside contact, `internal` if not.

| Extra column | Type | Required |
|---|---|---|
| `type` | `VARCHAR(8)` | Yes |

- Since COM-02, external mail goes to collaborators, who are users, so `contact_id` and `sender_contact_id` stay empty and this view reports every message as `internal`. The API tells external mail apart by the recipient being a collaborator; the database team decides whether to change the view.

### `message_recipient`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `message_id` | `BIGINT` | Yes |  | [`message`](#message)`.id` |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `contact_id` | `INT` | No |  |  |
|  | `type` | `ENUM('to', 'cc')` | Yes | `'to'` |  |
|  | `read_at` | `DATETIME` | No |  |  |
|  | `archived` | `TINYINT(1)` | Yes | `0` |  |

- Foreign key `fk_message_recipient_message_id`: (`message_id`) → `message` (`id`), on delete: cascade.
- Foreign key `fk_message_recipient_user_id`: (`user_id`) → `app_user` (`id`).
- Index `fk_message_recipient_message_id` (`message_id`).
- Index `fk_message_recipient_user_id` (`user_id`).
- Check `message_recipient_chk1`: `user_id is null <> (contact_id is null)`.
- `contact_id` is not used: an external recipient is a collaborator, who is a user, so `user_id` covers it (COM-02).

### `message_attachment`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `message_id` | `BIGINT` | Yes |  | [`message`](#message)`.id` |
|  | `name` | `VARCHAR(255)` | Yes |  |  |
|  | `file_path` | `VARCHAR(255)` | Yes |  |  |
|  | `mime_type` | `VARCHAR(100)` | Yes |  |  |
|  | `size_bytes` | `BIGINT` | Yes |  |  |

- Foreign key `fk_message_attachment_message_id`: (`message_id`) → `message` (`id`), on delete: cascade.
- Index `fk_message_attachment_message_id` (`message_id`).

### `customer_order`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

The amounts are not stored: [`v_customer_order`](#v_customer_order) adds up the lines.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `number` | `VARCHAR(20)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
|  | `order_date` | `DATE` | Yes |  |  |
|  | `channel` | `ENUM('phone', 'email', 'web')` | Yes |  |  |
|  | `status` | `ENUM('registered', 'in_logistics', 'delivered', 'cancelled', 'returned')` | Yes | `'registered'` |  |
| FK | `handled_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `notes` | `VARCHAR(500)` | No |  |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_customer_order_id_customer` (`id`, `customer_id`).
- Unique key `uq_customer_order_number` (`number`).
- Foreign key `fk_customer_order_customer_id`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_customer_order_handled_by`: (`handled_by`) → `app_user` (`id`).
- Index `fk_customer_order_customer_id` (`customer_id`).
- Index `fk_customer_order_handled_by` (`handled_by`).

### `v_customer_order`

A view with every column of [`customer_order`](#customer_order) plus its amounts, added up from [`order_line`](#order_line). VAT is rounded once for each rate.

| Extra column | Type | Required |
|---|---|---|
| `base_cents` | `BIGINT` | Yes |
| `tax_cents` | `BIGINT` | Yes |
| `total_cents` | `BIGINT` | Yes |

### `order_line`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `order_id` | `INT` | Yes |  | [`customer_order`](#customer_order)`.id` |
| FK | `product_id` | `INT` | Yes |  | [`product`](#product)`.id` |
|  | `quantity` | `INT` | Yes |  |  |
|  | `unit_price_cents` | `INT` | Yes |  |  |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes |  |  |

- Foreign key `fk_order_line_order_id`: (`order_id`) → `customer_order` (`id`), on delete: cascade.
- Foreign key `fk_order_line_product_id`: (`product_id`) → `product` (`id`).
- Index `fk_order_line_order_id` (`order_id`).
- Index `fk_order_line_product_id` (`product_id`).
- Check `order_line_chk1`: `quantity > 0`.
- Check `order_line_chk2`: `unit_price_cents >= 0`.

### `invoice`

The status is not stored: [`v_invoice`](#v_invoice) works it out from the payments and the due date. Only `voided` is.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `number` | `VARCHAR(20)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
|  | `issue_date` | `DATE` | Yes |  |  |
|  | `due_date` | `DATE` | Yes |  |  |
|  | `base_cents` | `INT` | Yes |  |  |
|  | `tax_cents` | `INT` | Yes |  |  |
|  | `total_cents` | `INT` | No | `generated: base_cents + tax_cents` |  |
|  | `installments` | `TINYINT` | Yes | `1` |  |
|  | `voided` | `TINYINT(1)` | Yes | `0` |  |
| FK | `issued_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Unique key `uq_invoice_number` (`number`).
- Foreign key `fk_invoice_customer_id`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_invoice_issued_by`: (`issued_by`) → `app_user` (`id`).
- Index `fk_invoice_customer_id` (`customer_id`).
- Index `fk_invoice_issued_by` (`issued_by`).
- Check `invoice_chk1`: `installments between 1 and 3`.
- Check `invoice_chk2`: `due_date >= issue_date`.
- Check `invoice_chk3`: `base_cents >= 0 and tax_cents >= 0`.

### `v_invoice`

A view with every column of [`invoice`](#invoice) plus its status: `voided`, `paid`, `overdue` or `pending`, in that order of preference.

| Extra column | Type | Required |
|---|---|---|
| `status` | `VARCHAR(7)` | No |

### `delivery_note`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `number` | `VARCHAR(20)` | Yes |  |  |
| UQ, FK | `order_id` | `INT` | Yes |  | [`customer_order`](#customer_order)`.id` |
| FK | `invoice_id` | `INT` | No |  | [`invoice`](#invoice)`.id` |
|  | `delivery_date` | `DATE` | No |  |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Unique key `uq_delivery_note_number` (`number`).
- Unique key `uq_delivery_note_order_id` (`order_id`).
- Foreign key `fk_delivery_note_invoice_id`: (`invoice_id`) → `invoice` (`id`), on delete: set null.
- Foreign key `fk_delivery_note_order_id`: (`order_id`) → `customer_order` (`id`).
- Index `fk_delivery_note_invoice_id` (`invoice_id`).

### `rate`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('letter', 'parcel')` | Yes |  |  |
|  | `name` | `VARCHAR(80)` | Yes |  |  |
|  | `max_weight_g` | `INT` | Yes |  |  |
|  | `max_length_cm` | `SMALLINT` | No |  |  |
|  | `max_width_cm` | `SMALLINT` | No |  |  |
|  | `max_height_cm` | `SMALLINT` | No |  |  |
|  | `price_cents` | `INT` | Yes |  |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Check `rate_chk1`: `max_weight_g > 0`.
- Check `rate_chk2`: `price_cents >= 0`.

### `pickup_point`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

The opening hours are in [`pickup_point_hours`](#pickup_point_hours).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `type` | `ENUM('own', 'external')` | Yes |  |  |
|  | `tax_id` | `VARCHAR(15)` | No |  |  |
|  | `phone` | `VARCHAR(20)` | No |  |  |
|  | `email` | `VARCHAR(150)` | No |  |  |
|  | `address` | `VARCHAR(200)` | Yes |  |  |
|  | `postal_code` | `CHAR(5)` | Yes |  |  |
|  | `city` | `VARCHAR(80)` | Yes |  |  |
|  | `latitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `longitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `commission_pct` | `DECIMAL(5,2)` | Yes | `0.00` |  |
| UQ, FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
| FK | `created_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_pickup_point_user_id` (`user_id`).
- Foreign key `fk_pickup_point_created_by`: (`created_by`) → `app_user` (`id`).
- Foreign key `fk_pickup_point_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `fk_pickup_point_created_by` (`created_by`).
- Check `pickup_point_chk1`: `commission_pct between 0 and 100`.

### `pickup_point_hours`

One row per day and time range. `weekday` goes from 1 (Monday) to 7 (Sunday).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `pickup_point_id` | `INT` | Yes |  | [`pickup_point`](#pickup_point)`.id` |
| PK | `weekday` | `TINYINT` | Yes |  |  |
| PK | `opens_at` | `TIME` | Yes |  |  |
|  | `closes_at` | `TIME` | Yes |  |  |

- Primary key over (`pickup_point_id`, `weekday`, `opens_at`).
- Foreign key `fk_pickup_point_hours_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`), on delete: cascade.
- Check `pickup_point_hours_chk1`: `weekday between 1 and 7`.
- Check `pickup_point_hours_chk2`: `closes_at > opens_at`.

### `warehouse`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `address` | `VARCHAR(200)` | Yes |  |  |
|  | `postal_code` | `CHAR(5)` | Yes |  |  |
|  | `city` | `VARCHAR(80)` | Yes |  |  |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |

- Unique key `uq_warehouse_name` (`name`).

### `warehouse_sector`

`capacity` is the number of parcels that fit. A trigger rejects a shipment in a full sector (see [Triggers](#triggers)).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `warehouse_id` | `INT` | Yes |  | [`warehouse`](#warehouse)`.id` |
|  | `code` | `VARCHAR(20)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |
|  | `capacity` | `INT` | Yes |  |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |

- Unique key `uq_warehouse_sector_code` (`warehouse_id`, `code`).
- Foreign key `fk_warehouse_sector_warehouse_id`: (`warehouse_id`) → `warehouse` (`id`).
- Check `warehouse_sector_chk1`: `capacity >= 0`.

### `shipment`

The status is not stored here: it is the last row of [`shipment_status_history`](#shipment_status_history), and [`v_shipment`](#v_shipment) exposes it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `tracking_code` | `VARCHAR(20)` | Yes |  |  |
| UQ | `qr_code` | `VARCHAR(64)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
|  | `order_id` | `INT` | No |  |  |
| FK | `original_shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
|  | `is_return` | `TINYINT(1)` | No | `generated: original_shipment_id is not null` |  |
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
| FK | `sector_id` | `INT` | No |  | [`warehouse_sector`](#warehouse_sector)`.id` |
| FK | `suggested_vehicle_id` | `INT` | No |  | [`vehicle`](#vehicle)`.id` |
|  | `weight_g` | `INT` | Yes |  |  |
|  | `length_cm` | `SMALLINT` | No |  |  |
|  | `width_cm` | `SMALLINT` | No |  |  |
|  | `height_cm` | `SMALLINT` | No |  |  |
|  | `amount_cents` | `INT` | Yes |  |  |
|  | `declared_value_cents` | `INT` | No |  |  |
|  | `pin_hash` | `VARCHAR(255)` | No |  |  |
| FK | `created_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_shipment_id_customer` (`id`, `customer_id`).
- Unique key `uq_shipment_qr_code` (`qr_code`).
- Unique key `uq_shipment_tracking_code` (`tracking_code`).
- Foreign key `fk_shipment_created_by`: (`created_by`) → `app_user` (`id`), on delete: set null.
- Foreign key `fk_shipment_customer_id`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_shipment_order_customer`: (`order_id`, `customer_id`) → `customer_order` (`id`, `customer_id`).
- Foreign key `fk_shipment_original_shipment_id`: (`original_shipment_id`) → `shipment` (`id`).
- Foreign key `fk_shipment_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`), on delete: set null.
- Foreign key `fk_shipment_rate_id`: (`rate_id`) → `rate` (`id`).
- Foreign key `fk_shipment_sector_id`: (`sector_id`) → `warehouse_sector` (`id`), on delete: set null.
- Foreign key `fk_shipment_suggested_vehicle_id`: (`suggested_vehicle_id`) → `vehicle` (`id`), on delete: set null.
- Index `fk_shipment_created_by` (`created_by`).
- Index `fk_shipment_customer_id` (`customer_id`).
- Index `fk_shipment_order_customer` (`order_id`, `customer_id`).
- Index `fk_shipment_original_shipment_id` (`original_shipment_id`).
- Index `fk_shipment_pickup_point_id` (`pickup_point_id`).
- Index `fk_shipment_rate_id` (`rate_id`).
- Index `fk_shipment_sector_id` (`sector_id`).
- Index `fk_shipment_suggested_vehicle_id` (`suggested_vehicle_id`).
- Check `shipment_chk1`: `weight_g > 0`.
- Check `shipment_chk2`: `amount_cents >= 0`.

### `v_shipment`

A view with every column of [`shipment`](#shipment) plus its current status, taken from [`shipment_status_history`](#shipment_status_history), and the estimated time of its last stop. Read the status of a shipment from here.

| Extra column | Type | Required |
|---|---|---|
| `status` | `ENUM('registered', 'paid', 'in_warehouse', 'assigned', 'out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled', 'incident')` | No |
| `status_sequence` | `INT` | No |
| `status_changed_at` | `DATETIME` | No |
| `estimated_time` | `DATETIME` | No |

### `shipment_status_history`

One row per status change, numbered per shipment by `sequence`. The current status of a shipment is the row with the highest `sequence`.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
|  | `sequence` | `INT` | Yes |  |  |
|  | `status` | `ENUM('registered', 'paid', 'in_warehouse', 'assigned', 'out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled', 'incident')` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `comment` | `VARCHAR(255)` | No |  |  |
|  | `changed_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Unique key `uq_shipment_status_history_sequence` (`shipment_id`, `sequence`).
- Foreign key `fk_shipment_status_history_shipment_id`: (`shipment_id`) → `shipment` (`id`), on delete: cascade.
- Foreign key `fk_shipment_status_history_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `fk_shipment_status_history_user_id` (`user_id`).
- Index `idx_shipment_status_history_time` (`shipment_id`, `changed_at`).
- Check `shipment_status_history_chk1`: `sequence > 0`.

### `payment`

`active_key` with its unique keys allows only one pending or collected payment per instalment.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `invoice_id` | `INT` | No |  | [`invoice`](#invoice)`.id` |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
|  | `amount_cents` | `INT` | Yes |  |  |
|  | `method` | `ENUM('cash', 'card', 'redsys', 'bank_transfer')` | Yes |  |  |
|  | `installment_number` | `TINYINT` | Yes | `1` |  |
|  | `status` | `ENUM('pending', 'collected', 'failed', 'refunded')` | Yes | `'pending'` |  |
| UQ | `redsys_reference` | `VARCHAR(40)` | No |  |  |
|  | `scheduled_date` | `DATE` | No |  |  |
|  | `paid_at` | `DATETIME` | No |  |  |
| FK | `recorded_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `active_key` | `TINYINT` | No | `generated: if(status in ('pending','collected'),1,NULL)` |  |

- Unique key `uq_payment_invoice_installment` (`invoice_id`, `installment_number`, `active_key`).
- Unique key `uq_payment_redsys_reference` (`redsys_reference`).
- Unique key `uq_payment_shipment_installment` (`shipment_id`, `installment_number`, `active_key`).
- Foreign key `fk_payment_invoice_id`: (`invoice_id`) → `invoice` (`id`).
- Foreign key `fk_payment_recorded_by`: (`recorded_by`) → `app_user` (`id`), on delete: set null.
- Foreign key `fk_payment_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_payment_recorded_by` (`recorded_by`).
- Check `payment_chk1`: `invoice_id is null <> (shipment_id is null)`.
- Check `payment_chk2`: `amount_cents >= 0`.
- Check `payment_chk3`: `installment_number between 1 and 3`.

### `commission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `pickup_point_id` | `INT` | Yes |  | [`pickup_point`](#pickup_point)`.id` |
| FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
|  | `amount_cents` | `INT` | Yes |  |  |
|  | `settled` | `TINYINT(1)` | Yes | `0` |  |
|  | `commission_date` | `DATE` | Yes |  |  |

- Unique key `uq_commission_shipment_point` (`shipment_id`, `pickup_point_id`).
- Foreign key `fk_commission_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_commission_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_commission_pickup_point_id` (`pickup_point_id`).
- Check `commission_chk1`: `amount_cents >= 0`.

### `vehicle_type`

The driving licence each type of vehicle needs.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `type` | `ENUM('motorbike', 'van', 'truck')` | Yes |  |  |
|  | `required_license` | `ENUM('A', 'B', 'C')` | Yes |  |  |

### `vehicle_model`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `make` | `VARCHAR(80)` | Yes |  |  |
|  | `model` | `VARCHAR(80)` | Yes |  |  |

- Unique key `uq_vehicle_model` (`make`, `model`).

### `vehicle`

The make and model are in [`vehicle_model`](#vehicle_model) and the licence in [`vehicle_type`](#vehicle_type). [`v_vehicle`](#v_vehicle) joins them.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `plate_number` | `VARCHAR(10)` | Yes |  |  |
| FK | `type` | `ENUM('motorbike', 'van', 'truck')` | Yes |  | [`vehicle_type`](#vehicle_type)`.type` |
| FK | `model_id` | `INT` | No |  | [`vehicle_model`](#vehicle_model)`.id` |
|  | `max_load_kg` | `DECIMAL(7,2)` | Yes |  |  |
|  | `max_volume_m3` | `DECIMAL(6,2)` | No |  |  |
|  | `mileage` | `INT` | Yes | `0` |  |
|  | `inspection_date` | `DATE` | No |  |  |
|  | `next_service_date` | `DATE` | No |  |  |
|  | `status` | `ENUM('active', 'broken_down', 'in_workshop', 'decommissioned')` | Yes | `'active'` |  |
|  | `notes` | `VARCHAR(255)` | No |  |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_vehicle_plate_number` (`plate_number`).
- Foreign key `fk_vehicle_model_id`: (`model_id`) → `vehicle_model` (`id`).
- Foreign key `fk_vehicle_type`: (`type`) → `vehicle_type` (`type`).
- Index `fk_vehicle_model_id` (`model_id`).
- Index `fk_vehicle_type` (`type`).
- Check `vehicle_chk1`: `max_load_kg > 0`.
- Check `vehicle_chk2`: `mileage >= 0`.

### `v_vehicle`

A view with every column of [`vehicle`](#vehicle) plus its make, model and required licence.

| Extra column | Type | Required |
|---|---|---|
| `make` | `VARCHAR(80)` | No |
| `model` | `VARCHAR(80)` | No |
| `required_license` | `ENUM('A', 'B', 'C')` | Yes |

### `driver`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ, FK | `user_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `available` | `TINYINT(1)` | Yes | `1` |  |
|  | `unavailable_reason` | `VARCHAR(100)` | No |  |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_driver_user_id` (`user_id`).
- Foreign key `fk_driver_user_id`: (`user_id`) → `app_user` (`id`).

### `driver_license`

One row per licence of the driver.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `driver_id` | `INT` | Yes |  | [`driver`](#driver)`.id` |
| PK | `license` | `ENUM('A', 'B', 'C')` | Yes |  |  |

- Primary key over (`driver_id`, `license`).
- Foreign key `fk_driver_license_driver_id`: (`driver_id`) → `driver` (`id`), on delete: cascade.

### `vehicle_assignment`

`active_key` with its unique keys allows one active assignment per vehicle and per driver each day. Rescues do not count.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | Yes |  | [`vehicle`](#vehicle)`.id` |
| FK | `driver_id` | `INT` | Yes |  | [`driver`](#driver)`.id` |
|  | `assignment_date` | `DATE` | Yes |  |  |
|  | `source` | `ENUM('automatic', 'manual', 'rescue')` | Yes | `'manual'` |  |
|  | `status` | `ENUM('proposed', 'confirmed', 'cancelled')` | Yes | `'proposed'` |  |
| FK | `confirmed_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `active_key` | `TINYINT` | No | `generated: if(status <> 'cancelled' and source <> 'rescue',1,NULL)` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_vehicle_assignment_driver_day` (`driver_id`, `assignment_date`, `active_key`).
- Unique key `uq_vehicle_assignment_vehicle_day` (`vehicle_id`, `assignment_date`, `active_key`).
- Foreign key `fk_vehicle_assignment_confirmed_by`: (`confirmed_by`) → `app_user` (`id`), on delete: set null.
- Foreign key `fk_vehicle_assignment_driver_id`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_vehicle_assignment_vehicle_id`: (`vehicle_id`) → `vehicle` (`id`).
- Index `fk_vehicle_assignment_confirmed_by` (`confirmed_by`).
- Index `idx_vehicle_assignment_date` (`assignment_date`, `vehicle_id`).

### `route`

The date, the vehicle and the driver are the ones of the assignment: [`v_route`](#v_route) exposes them. `open_key` with its unique key allows one open route per assignment.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `assignment_id` | `INT` | Yes |  | [`vehicle_assignment`](#vehicle_assignment)`.id` |
|  | `status` | `ENUM('proposed', 'confirmed', 'in_progress', 'closed')` | Yes | `'proposed'` |  |
|  | `deviation_threshold_m` | `INT` | Yes | `500` |  |
|  | `route_geometry` | `LONGTEXT` | No |  |  |
| FK | `confirmed_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `confirmed_at` | `DATETIME` | No |  |  |
|  | `started_at` | `DATETIME` | No |  |  |
|  | `finished_at` | `DATETIME` | No |  |  |
|  | `open_key` | `TINYINT` | No | `generated: if(status <> 'closed',1,NULL)` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_route_open_assignment` (`assignment_id`, `open_key`).
- Foreign key `fk_route_assignment_id`: (`assignment_id`) → `vehicle_assignment` (`id`).
- Foreign key `fk_route_confirmed_by`: (`confirmed_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_route_confirmed_by` (`confirmed_by`).
- Check `route_chk1`: `deviation_threshold_m > 0`.
- Check `route_chk2`: `finished_at is null or started_at is not null and finished_at >= started_at`.
- `route_geometry` must be valid JSON.

### `v_route`

A view with every column of [`route`](#route) plus the date, vehicle and driver of its assignment.

| Extra column | Type | Required |
|---|---|---|
| `route_date` | `DATE` | Yes |
| `vehicle_id` | `INT` | Yes |
| `driver_id` | `INT` | Yes |

### `route_stop`

`pending_key` with its unique key stops a shipment from having two pending stops of the same kind.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `route_id` | `INT` | Yes |  | [`route`](#route)`.id` |
|  | `stop_order` | `SMALLINT` | Yes |  |  |
|  | `type` | `ENUM('delivery', 'pickup', 'pickup_point')` | Yes |  |  |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
|  | `estimated_time` | `DATETIME` | No |  |  |
|  | `actual_time` | `DATETIME` | No |  |  |
|  | `status` | `ENUM('pending', 'done', 'cancelled', 'failed', 'reassigned')` | Yes | `'pending'` |  |
|  | `failure_reason` | `VARCHAR(255)` | No |  |  |
| FK | `reassigned_from_route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `pending_key` | `TINYINT` | No | `generated: if(status = 'pending',if(type = 'pickup',1,2),NULL)` |  |

- Unique key `uq_route_stop_order` (`route_id`, `stop_order`).
- Unique key `uq_route_stop_pending_shipment` (`shipment_id`, `pending_key`).
- Foreign key `fk_route_stop_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_route_stop_reassigned_from_route_id`: (`reassigned_from_route_id`) → `route` (`id`), on delete: set null.
- Foreign key `fk_route_stop_route_id`: (`route_id`) → `route` (`id`), on delete: cascade.
- Foreign key `fk_route_stop_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_route_stop_pickup_point_id` (`pickup_point_id`).
- Index `fk_route_stop_reassigned_from_route_id` (`reassigned_from_route_id`).
- Check `route_stop_chk1`: `type in ('delivery','pickup') and shipment_id is not null or type = 'pickup_point' and pickup_point_id is not null`.
- Check `route_stop_chk2`: `failure_reason is null or status = 'failed'`.

### `delivery`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ, FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
| FK | `driver_id` | `INT` | No |  | [`driver`](#driver)`.id` |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
|  | `receiver_name` | `VARCHAR(150)` | Yes |  |  |
|  | `receiver_id_number` | `VARCHAR(9)` | Yes |  |  |
|  | `id_number_valid` | `TINYINT(1)` | Yes | `0` |  |
|  | `signature_path` | `VARCHAR(255)` | Yes |  |  |
|  | `pin_verified` | `TINYINT(1)` | No |  |  |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `delivered_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Unique key `uq_delivery_shipment_id` (`shipment_id`).
- Foreign key `fk_delivery_driver_id`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_delivery_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_delivery_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_delivery_driver_id` (`driver_id`).
- Index `fk_delivery_pickup_point_id` (`pickup_point_id`).
- Check `delivery_chk1`: `driver_id is null <> (pickup_point_id is null)`.

### `vehicle_incident`

It belongs to a route or to a vehicle, never both. [`v_vehicle_incident`](#v_vehicle_incident) always gives the vehicle and the driver.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | No |  | [`vehicle`](#vehicle)`.id` |
| FK | `driver_id` | `INT` | No |  | [`driver`](#driver)`.id` |
| FK | `route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `type` | `ENUM('breakdown', 'flat_tire', 'accident', 'out_of_fuel', 'other')` | Yes |  |  |
|  | `source` | `ENUM('app_button', 'automatic_detection', 'manager')` | Yes |  |  |
|  | `description` | `VARCHAR(500)` | No |  |  |
|  | `latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `status` | `ENUM('open', 'rescue_in_progress', 'resolved')` | Yes | `'open'` |  |
| FK | `rescue_route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `reported_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `resolved_at` | `DATETIME` | No |  |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Foreign key `fk_vehicle_incident_driver_id`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_vehicle_incident_rescue_route_id`: (`rescue_route_id`) → `route` (`id`), on delete: set null.
- Foreign key `fk_vehicle_incident_route_id`: (`route_id`) → `route` (`id`).
- Foreign key `fk_vehicle_incident_vehicle_id`: (`vehicle_id`) → `vehicle` (`id`).
- Index `fk_vehicle_incident_driver_id` (`driver_id`).
- Index `fk_vehicle_incident_rescue_route_id` (`rescue_route_id`).
- Index `fk_vehicle_incident_route_id` (`route_id`).
- Index `fk_vehicle_incident_vehicle_id` (`vehicle_id`).
- Check `vehicle_incident_chk1`: `vehicle_id is null <> (route_id is null)`.
- Check `vehicle_incident_chk2`: `route_id is null or driver_id is null`.

### `v_vehicle_incident`

A view with every column of [`vehicle_incident`](#vehicle_incident) with the vehicle and the driver taken from the route when the incident belongs to one, plus the vehicle of the rescue route.

| Extra column | Type | Required |
|---|---|---|
| `rescue_vehicle_id` | `INT` | No |

### `vehicle_position`

It belongs to a route or to a vehicle, never both. [`v_vehicle_position`](#v_vehicle_position) always gives the vehicle.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | No |  | [`vehicle`](#vehicle)`.id` |
| FK | `route_id` | `INT` | No |  | [`route`](#route)`.id` |
|  | `latitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `longitude` | `DECIMAL(9,6)` | Yes |  |  |
|  | `speed_kmh` | `DECIMAL(5,1)` | No |  |  |
|  | `simulated` | `TINYINT(1)` | Yes | `0` |  |
|  | `recorded_at` | `DATETIME(3)` | Yes | `CURRENT_TIMESTAMP(3)` |  |

- Foreign key `fk_vehicle_position_route_id`: (`route_id`) → `route` (`id`).
- Foreign key `fk_vehicle_position_vehicle_id`: (`vehicle_id`) → `vehicle` (`id`).
- Index `idx_vehicle_position_route_time` (`route_id`, `recorded_at`).
- Index `idx_vehicle_position_time` (`vehicle_id`, `recorded_at`).
- Check `vehicle_position_chk1`: `vehicle_id is null <> (route_id is null)`.

### `v_vehicle_position`

A view with every column of [`vehicle_position`](#vehicle_position) with the vehicle taken from the route when the position belongs to one.

### `vehicle_maintenance`

It belongs to a vehicle or to the incident that caused it, never both. [`v_vehicle_maintenance`](#v_vehicle_maintenance) always gives the vehicle.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `vehicle_id` | `INT` | No |  | [`vehicle`](#vehicle)`.id` |
|  | `type` | `ENUM('service', 'inspection', 'repair')` | Yes |  |  |
| FK | `incident_id` | `INT` | No |  | [`vehicle_incident`](#vehicle_incident)`.id` |
|  | `description` | `VARCHAR(500)` | No |  |  |
|  | `workshop` | `VARCHAR(150)` | No |  |  |
|  | `start_date` | `DATE` | Yes |  |  |
|  | `expected_end_date` | `DATE` | No |  |  |
|  | `end_date` | `DATE` | No |  |  |
|  | `mileage` | `INT` | No |  |  |
|  | `cost_cents` | `INT` | No |  |  |
| FK | `document_id` | `INT` | No |  | [`document`](#document)`.id` |
|  | `status` | `ENUM('scheduled', 'in_workshop', 'completed', 'cancelled')` | Yes | `'scheduled'` |  |
| FK | `recorded_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Foreign key `fk_vehicle_maintenance_document_id`: (`document_id`) → `document` (`id`), on delete: set null.
- Foreign key `fk_vehicle_maintenance_incident_id`: (`incident_id`) → `vehicle_incident` (`id`).
- Foreign key `fk_vehicle_maintenance_recorded_by`: (`recorded_by`) → `app_user` (`id`).
- Foreign key `fk_vehicle_maintenance_vehicle_id`: (`vehicle_id`) → `vehicle` (`id`).
- Index `fk_vehicle_maintenance_document_id` (`document_id`).
- Index `fk_vehicle_maintenance_incident_id` (`incident_id`).
- Index `fk_vehicle_maintenance_recorded_by` (`recorded_by`).
- Index `fk_vehicle_maintenance_vehicle_id` (`vehicle_id`).
- Check `vehicle_maintenance_chk1`: `cost_cents is null or cost_cents >= 0`.
- Check `vehicle_maintenance_chk2`: `vehicle_id is null <> (incident_id is null)`.

### `v_vehicle_maintenance`

A view with every column of [`vehicle_maintenance`](#vehicle_maintenance) with the vehicle taken from the incident, or from its route, when the maintenance comes from one.

### `folder`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
| FK | `parent_folder_id` | `INT` | No |  | [`folder`](#folder)`.id` |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
| FK | `customer_id` | `INT` | No |  | [`customer`](#customer)`.id` |
| FK | `owner_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Unique key `uq_folder_parent_name` (`parent_folder_id`, `name`).
- Foreign key `fk_folder_customer_id`: (`customer_id`) → `customer` (`id`), on delete: set null.
- Foreign key `fk_folder_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Foreign key `fk_folder_owner_id`: (`owner_id`) → `app_user` (`id`).
- Foreign key `fk_folder_parent_folder_id`: (`parent_folder_id`) → `folder` (`id`), on delete: set null.
- Index `fk_folder_customer_id` (`customer_id`).
- Index `fk_folder_department_id` (`department_id`).
- Index `fk_folder_owner_id` (`owner_id`).

### `folder_permission`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `folder_id` | `INT` | Yes |  | [`folder`](#folder)`.id` |
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
|  | `access_level` | `ENUM('view', 'edit')` | Yes | `'view'` |  |

- Primary key over (`folder_id`, `role_id`).
- Foreign key `fk_folder_permission_folder_id`: (`folder_id`) → `folder` (`id`), on delete: cascade.
- Foreign key `fk_folder_permission_role_id`: (`role_id`) → `role` (`id`), on delete: cascade.
- Index `fk_folder_permission_role_id` (`role_id`).

### `document`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `folder_id` | `INT` | Yes |  | [`folder`](#folder)`.id` |
|  | `name` | `VARCHAR(255)` | Yes |  |  |
|  | `file_path` | `VARCHAR(255)` | Yes |  |  |
|  | `mime_type` | `VARCHAR(100)` | Yes |  |  |
|  | `size_bytes` | `BIGINT` | Yes |  |  |
| FK | `owner_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
| FK | `order_id` | `INT` | No |  | [`customer_order`](#customer_order)`.id` |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |

- Foreign key `fk_document_folder_id`: (`folder_id`) → `folder` (`id`).
- Foreign key `fk_document_order_id`: (`order_id`) → `customer_order` (`id`), on delete: set null.
- Foreign key `fk_document_owner_id`: (`owner_id`) → `app_user` (`id`).
- Foreign key `fk_document_shipment_id`: (`shipment_id`) → `shipment` (`id`), on delete: set null.
- Index `fk_document_folder_id` (`folder_id`).
- Index `fk_document_order_id` (`order_id`).
- Index `fk_document_owner_id` (`owner_id`).
- Index `fk_document_shipment_id` (`shipment_id`).

### `complaint`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
|  | `shipment_id` | `INT` | No |  |  |
|  | `order_id` | `INT` | No |  |  |
|  | `channel` | `ENUM('phone', 'email')` | Yes |  |  |
|  | `description` | `TEXT` | Yes |  |  |
|  | `status` | `ENUM('open', 'in_progress', 'resolved', 'rejected')` | Yes | `'open'` |  |
| FK | `document_id` | `INT` | No |  | [`document`](#document)`.id` |
| FK | `handled_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `closed_at` | `DATETIME` | No |  |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Foreign key `fk_complaint_customer_id`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_complaint_document_id`: (`document_id`) → `document` (`id`), on delete: set null.
- Foreign key `fk_complaint_handled_by`: (`handled_by`) → `app_user` (`id`).
- Foreign key `fk_complaint_order_customer`: (`order_id`, `customer_id`) → `customer_order` (`id`, `customer_id`).
- Foreign key `fk_complaint_shipment_customer`: (`shipment_id`, `customer_id`) → `shipment` (`id`, `customer_id`).
- Index `fk_complaint_customer_id` (`customer_id`).
- Index `fk_complaint_document_id` (`document_id`).
- Index `fk_complaint_handled_by` (`handled_by`).
- Index `fk_complaint_order_customer` (`order_id`, `customer_id`).
- Index `fk_complaint_shipment_customer` (`shipment_id`, `customer_id`).
- Check `complaint_chk1`: `shipment_id is null or order_id is null`.

### `alert`

> **Columns pending confirmation from the database team.** The database analysis of December 16, 2026 reports outdated fields in this table. The columns below are those of the December 15 check and may be wrong. See [Pending confirmation](#pending-confirmation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('low_stock', 'non_payment', 'pending_invoice', 'route_deviation', 'invalid_id', 'delivery_cancellation', 'pending_return', 'data_modified', 'vehicle_breakdown', 'vehicle_stopped', 'vehicle_service_due')` | Yes |  |  |
|  | `entity` | `VARCHAR(50)` | Yes |  |  |
|  | `entity_id` | `BIGINT` | Yes |  |  |
|  | `message` | `VARCHAR(255)` | Yes |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `is_read` | `TINYINT(1)` | Yes | `0` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Foreign key `fk_alert_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Foreign key `fk_alert_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `idx_alert_department_unread` (`department_id`, `is_read`).
- Index `idx_alert_user_unread` (`user_id`, `is_read`).

### `collaborator`

> **Columns pending confirmation from the database team.** The table exists (2 rows on December 16, 2026) and the columns are not in the analysis. Known: there is one user account per collaborating company, not several ([`specification.md`](specification.md)).

### `logistics_application`

> **Columns pending confirmation from the database team.** The table exists (2 rows on December 16, 2026) and the columns are not in the analysis.

### `sales_agreement`

> **Columns pending confirmation from the database team.** The table exists (empty on December 16, 2026) and the columns are not in the analysis.

### `sales_negotiation_step`

> **Columns pending confirmation from the database team.** The table exists (empty on December 16, 2026) and the columns are not in the analysis.

### `seller_payout`

> **Columns pending confirmation from the database team.** The table exists (empty on December 16, 2026) and the columns are not in the analysis. Known gap: an occasional seller is paid when the customer confirms receipt of the order, and no table stores that confirmation.

## Tables of the Android app

> **Owned by the Android app, not by the API.** These nine tables hold the languages, texts, images and user manual of that app. The specification does not ask for them and the API does not use them. The database team and the app team decide their columns; this document only records that they exist. Columns pending confirmation.

| Table | Rows on December 16, 2026 |
|---|---|
| `language` | 2 |
| `screen` | 2 |
| `text` | 0 |
| `text_translation` | 0 |
| `image` | 0 |
| `image_file` | 0 |
| `image_translation` | 0 |
| `manual_section` | 0 |
| `manual_block` | 0 |

## Pending confirmation

The database analysis of December 16, 2026 was done reading the real database, and it gives structure and counts, not column definitions. To finish this document the database team must export the definitions, with `SHOW CREATE TABLE` for each table or `mysqldump --no-data` for the schema. What is missing:

| Item | What is missing |
|---|---|
| 14 new tables | Every column, key, index and check (see the marks ‡ above) |
| `message`, `message_recipient`, `delivery`, `product`, `pickup_point`, `order_line`, `customer_order`, `alert` | The current columns: the analysis says some are outdated, without saying which |
| Views | 17 exist and 10 are documented here |
| Triggers | 26 exist and 6 are documented here |

Whoever receives the export updates this document in a PR that closes the pending items.

## Triggers

They reject the change with an error that the application must handle. Only 6 of the 26 triggers of the database are documented here (see [Pending confirmation](#pending-confirmation)).

| Trigger | When | Rejects |
|---|---|---|
| `trg_shipment_sector_insert`, `trg_shipment_sector_update` | A shipment goes into a warehouse sector | The sector is full. Shipments that are out for delivery, at a pickup point, delivered or cancelled do not take space |
| `trg_delivery_note_customer_insert`, `trg_delivery_note_customer_update` | A delivery note is linked to an invoice | The invoice and the order belong to different customers |
| `trg_invoice_customer_update` | The customer of an invoice changes | The invoice already has delivery notes |
| `trg_customer_order_customer_update` | The customer of an order changes | The order already has a delivery note |
