# Data model

The database of amaSón: 70 tables, 18 views and 26 triggers. Every table uses the InnoDB engine, the `utf8mb4` character set and the `utf8mb4_unicode_ci` collation.

**The database wins.** Where this document and the shared database disagree, the database is right and this document is fixed. Every table, view and trigger was checked on December 17, 2026 against an export of the database, kept in [`0000_baseline.sql`](database/0000_baseline.sql). The numbered scripts merged after it are described here too, also before the database team runs them.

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

## Entity-relationship diagrams

- [Full physical schema (SVG)](diagrams/physical-schema.svg) and [Graphviz source](diagrams/physical-schema.dot). It contains all 70 base tables, 590 columns and 142 foreign keys from the local MariaDB schema through script 0025. The environment prefix is omitted from table names. The 18 read-only views are described below.
- [Logistics and order relationships (SVG)](diagrams/logistics-relationships.svg) and [Graphviz source](diagrams/logistics-relationships.dot). This detail shows the routes and pickup points through `route_stop`, the unique pair `(pickup_point_id, point_number)` in `shipment`, and both order pickup points. Amber rows and teal connectors highlight these relationships. It shows key columns and selected attributes for the presentation.

The diagrams include `auth_registration` and `auth_customer_access` from scripts [0016](database/0016_create_auth_registration.sql) and [0017](database/0017_create_auth_customer_access.sql), which are present in the physical schema and not yet listed in the table catalogue below. To edit or regenerate an image, change its `.dot` source and run `dot -Tsvg source.dot -o image.svg` with Graphviz. No data rows or connection settings are included.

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
| [`role`](#role) | 7 | `app_user`, `department` |
| [`permission`](#permission) | 4 | `department` |
| [`role_permission`](#role_permission) | 2 | `permission`, `role` |
| [`user_role`](#user_role) | 4 | `app_user`, `role` |
| [`audit_log`](#audit_log) | 9 | `app_user` |
| [`event`](#event) | 7 | — |
| [`event_receipt`](#event_receipt) | 2 | — |
| [`setting`](#setting) | 5 | `app_user` |
| [`province`](#province) | 2 | — |
| [`customer`](#customer) | 20 | `app_user` |
| [`v_customer`](#v_customer) (view) | 21 | `customer` |
| [`supplier`](#supplier) | 10 | — |
| [`product`](#product) | 19 | `collaborator`, `supplier` |
| [`product_translation`](#product_translation) | 4 | `product` |
| [`message`](#message) | 9 | `app_user`, `message` |
| [`v_message`](#v_message) (view) | 10 | `message` |
| [`message_recipient`](#message_recipient) | 6 | `app_user`, `message` |
| [`message_attachment`](#message_attachment) | 6 | `message` |
| [`customer_order`](#customer_order) | 13 | `app_user`, `customer`, `pickup_point` |
| [`v_customer_order`](#v_customer_order) (view) | 16 | `customer_order` |
| [`order_line`](#order_line) | 8 | `customer_order`, `product`, `sales_agreement`, `seller_payout` |
| [`v_order_line`](#v_order_line) (view) | 10 | `order_line` |
| [`invoice`](#invoice) | 12 | `app_user`, `customer` |
| [`v_invoice`](#v_invoice) (view) | 13 | `invoice` |
| [`delivery_note`](#delivery_note) | 6 | `customer_order`, `invoice` |
| [`rate`](#rate) | 11 | — |
| [`pickup_point`](#pickup_point) | 21 | `app_user`, `collaborator` |
| [`v_pickup_point_counters`](#v_pickup_point_counters) (view) | 4 | `pickup_point`, `shipment`, `customer_order` |
| [`pickup_point_hours`](#pickup_point_hours) | 4 | `pickup_point` |
| [`warehouse`](#warehouse) | 8 | — |
| [`warehouse_sector`](#warehouse_sector) | 6 | `warehouse` |
| [`shipment`](#shipment) | 39 | `app_user`, `customer`, `customer_order`, `pickup_point`, `rate`, `shipment`, `vehicle`, `warehouse_sector` |
| [`shipment_reception`](#shipment_reception) | 11 | `app_user`, `pickup_point`, `shipment` |
| [`v_shipment`](#v_shipment) (view) | 43 | `shipment` |
| [`shipment_status_history`](#shipment_status_history) | 9 | `app_user`, `shipment` |
| [`payment`](#payment) | 13 | `app_user`, `customer_order`, `invoice`, `shipment` |
| [`commission`](#commission) | 6 | `pickup_point`, `shipment` |
| [`vehicle_type`](#vehicle_type) | 2 | — |
| [`vehicle_model`](#vehicle_model) | 3 | — |
| [`vehicle`](#vehicle) | 13 | `vehicle_model`, `vehicle_type`, `warehouse` |
| [`v_vehicle`](#v_vehicle) (view) | 16 | `vehicle` |
| [`driver`](#driver) | 5 | `app_user` |
| [`driver_license`](#driver_license) | 2 | `driver` |
| [`vehicle_assignment`](#vehicle_assignment) | 10 | `app_user`, `driver`, `vehicle` |
| [`route`](#route) | 12 | `app_user`, `vehicle_assignment` |
| [`v_route`](#v_route) (view) | 15 | `route` |
| [`route_stop`](#route_stop) | 12 | `pickup_point`, `route`, `shipment` |
| [`delivery`](#delivery) | 9 | `driver`, `pickup_point`, `shipment` |
| [`v_delivery`](#v_delivery) (view) | 13 | `delivery` |
| [`vehicle_incident`](#vehicle_incident) | 14 | `driver`, `route`, `vehicle` |
| [`v_vehicle_incident`](#v_vehicle_incident) (view) | 15 | `vehicle_incident` |
| [`vehicle_position`](#vehicle_position) | 8 | `route`, `vehicle` |
| [`v_vehicle_position`](#v_vehicle_position) (view) | 8 | `vehicle_position` |
| [`vehicle_maintenance`](#vehicle_maintenance) | 16 | `app_user`, `document`, `vehicle`, `vehicle_incident` |
| [`v_vehicle_maintenance`](#v_vehicle_maintenance) (view) | 16 | `vehicle_maintenance` |
| [`folder`](#folder) | 8 | `app_user`, `customer`, `department`, `folder` |
| [`folder_permission`](#folder_permission) | 3 | `folder`, `role` |
| [`folder_grant`](#folder_grant) | 6 | `app_user`, `department`, `folder` |
| [`document`](#document) | 12 | `app_user`, `customer_order`, `folder`, `shipment` |
| [`document_permission`](#document_permission) | 3 | `document`, `role` |
| [`document_grant`](#document_grant) | 6 | `app_user`, `department`, `document` |
| [`complaint`](#complaint) | 12 | `app_user`, `customer`, `customer_order`, `document`, `shipment` |
| [`alert`](#alert) | 9 | `app_user`, `department` |
| [`collaborator`](#collaborator) | 16 | `app_user` |
| [`v_collaborator`](#v_collaborator) (view) | 19 | `collaborator` |
| [`logistics_application`](#logistics_application) | 11 | `app_user`, `collaborator` |
| [`logistics_application_hours`](#logistics_application_hours) | 4 | `logistics_application` |
| [`seller_application`](#seller_application) | 9 | `app_user`, `collaborator` |
| [`sales_agreement`](#sales_agreement) | 12 | `app_user`, `collaborator`, `document`, `sales_negotiation_step` |
| [`v_sales_agreement`](#v_sales_agreement) (view) | 17 | `sales_agreement` |
| [`sales_negotiation_step`](#sales_negotiation_step) | 9 | `app_user`, `sales_agreement` |
| [`seller_payout`](#seller_payout) | 6 | `app_user`, `collaborator` |
| [`v_seller_payout`](#v_seller_payout) (view) | 9 | `seller_payout` |
| [`language`](#language) § | 5 | — |
| [`screen`](#screen) § | 4 | — |
| [`text`](#text) § | 4 | `screen` |
| [`text_translation`](#text_translation) § | 6 | `app_user`, `language`, `text` |
| [`v_text`](#v_text) (view) § | 7 | `text` |
| [`image`](#image) § | 4 | `screen` |
| [`image_translation`](#image_translation) § | 7 | `app_user`, `image`, `image_file`, `language` |
| [`image_file`](#image_file) § | 7 | `app_user` |
| [`v_image`](#v_image) (view) § | 8 | `image` |
| [`manual_section`](#manual_section) § | 9 | `department`, `manual_section`, `screen`, `text` |
| [`manual_block`](#manual_block) § | 5 | `image`, `manual_section`, `text` |

§ Owned by the Android app, not by the API.

New in `0025_add_evaluation_schema.sql` (#547): vehicle bases, unique point and route codes, order points, minivans, file owner access, audit actions and pickup point counters. Pending application by the database team. The previous API can still insert rows without supplying the new fields.

### `department`

Sales and accounting belong to Administración, not to departments of their own: `docs/database/0023_merge_sales_and_accounting_into_administration.sql` (#481) moves everything of "Comercial", "Ventas" and "Contabilidad" there and deletes them. Pending: not yet run on the shared database.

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

`department_key` with its unique key also stops two roles without a department from having the same name.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(60)` | Yes |  |  |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `description` | `VARCHAR(255)` | No |  |  |
| FK | `created_by` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `department_key` | `INT` | No | `generated: ifnull(department_id,0)` |  |

- Unique key `uq_role_department_name` (`department_id`, `name`).
- Unique key `uq_role_name` (`department_key`, `name`).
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

`started`, `abandoned` and `failed` are for processes, not for changes to a record. In these entries `entity` is the block and `data_after` holds the process and its detail (JSON). [`0002_add_audit_log_process_actions.sql`](database/0002_add_audit_log_process_actions.sql) adds the three values. Script `0025_add_evaluation_schema.sql` (#547) adds `denied` and `logout` for rejected requests and session termination.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `action` | `ENUM('create', 'update', 'delete', 'read', 'login', 'login_failed', 'download', 'started', 'abandoned', 'failed', 'denied', 'logout')` | Yes |  |  |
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

### `event`

The log of domain events ([ADR 0005](adr/0005-domain-event-bus.md)) and the outbox of NATS ([ADR 0009](adr/0009-event-driven-service-split.md)). `source` is the service that publishes the event, and `published_at` is empty until JetStream acknowledges it. With JetStream enabled, the API appends its events in the transaction that changes the business data. Store payments write `payment.confirmed` under `public-api`; the monolith also relays that source until the service is extracted.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `VARCHAR(64)` | Yes |  |  |
|  | `data` | `LONGTEXT` | Yes |  |  |
|  | `actor` | `VARCHAR(150)` | No |  |  |
|  | `occurred_at` | `DATETIME(3)` | Yes |  |  |
|  | `source` | `VARCHAR(40)` | Yes |  |  |
|  | `published_at` | `DATETIME(3)` | No |  |  |

- Index `idx_event_outbox` (`source`, `published_at`, `id`).
- Index `idx_event_type_time` (`type`, `occurred_at`).
- `data` must be valid JSON.

### `event_receipt`

Script `0010_create_event_receipts.sql` adds these receipts. The API alert
consumer writes a receipt in the same transaction as the alerts it raises.
The receipt stays committed when JetStream retries an already handled event.

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `consumer` | `VARCHAR(80)` | Yes |
| PK | `event_id` | `BIGINT UNSIGNED` | Yes |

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

`billing_approved` says that administration lets this company send parcels through the API and pay them by invoice (script `0027`).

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
|  | `billing_approved` | `TINYINT(1)` | Yes | `0` |  |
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
- Check `customer_chk3`: `billing_mode = 'fixed_date' = (billing_day is not null)`.
- Check `customer_chk4`: `latitude is null = (longitude is null) and (latitude is null or latitude between -90 and 90 and longitude between -180 and 180)`.
- Check `customer_chk5`: `postal_code is null or postal_code regexp '^[0-9]{5}$'`.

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

A product with `collaborator_id` belongs to a marketplace seller.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `supplier_id` | `INT` | No |  | [`supplier`](#supplier)`.id` |
| FK | `collaborator_id` | `INT` | No |  | [`collaborator`](#collaborator)`.id` |
| UQ | `reference` | `VARCHAR(40)` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |
|  | `is_own` | `TINYINT(1)` | Yes | `0` |  |
|  | `price_cents` | `INT` | No |  |  |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes | `21.00` |  |
|  | `weight_g` | `INT` | No |  |  |
|  | `length_cm` | `SMALLINT` | No |  |  |
|  | `width_cm` | `SMALLINT` | No |  |  |
|  | `height_cm` | `SMALLINT` | No |  |  |
|  | `stock` | `INT` | No |  |  |
|  | `min_stock` | `INT` | No |  |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_product_reference` (`reference`).
- Foreign key `fk_product_collaborator_id`: (`collaborator_id`) → `collaborator` (`id`).
- Foreign key `fk_product_supplier_id`: (`supplier_id`) → `supplier` (`id`), on delete: set null.
- Index `fk_product_collaborator_id` (`collaborator_id`).
- Index `fk_product_supplier_id` (`supplier_id`).
- Check `product_chk1`: `price_cents is null or price_cents >= 0`.
- Check `product_chk2`: `vat_rate >= 0`.
- Check `product_chk3`: `stock is null or stock >= 0`.
- Check `product_chk4`: `min_stock is null or min_stock >= 0`.
- Check `product_chk5`: `collaborator_id is null or is_own = 0 and price_cents is not null`.
- Check `product_dimensions_chk`: each dimension is NULL or strictly positive, added by script 0026.

### `product_translation`

The name and description of a [`product`](#product) in each language of the public web ([ADR 0009](adr/0009-event-driven-service-split.md)). Without a row for a language, the API shows the Spanish text.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `product_id` | `INT` | Yes |  | [`product`](#product)`.id` |
| PK | `language` | `ENUM('es', 'en')` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
|  | `description` | `TEXT` | No |  |  |

- Primary key over (`product_id`, `language`).
- Foreign key `fk_product_translation_product_id`: (`product_id`) → `product` (`id`), on delete: cascade.

### `message`

**Not used by the API** since December 21, 2026 (PO, issue 533): every employee's mail is kept in their own mailbox on the mail server ([ADR 0011](adr/0011-own-mail-server.md)), never in the database. This table, [`v_message`](#v_message), [`message_recipient`](#message_recipient) and [`message_attachment`](#message_attachment) keep only the messages written before then, which are not migrated. Dropping them is for the database team.

A message has `sender_id` if it comes from an account. If not, or if outside mail could not be authenticated, it has the address in `sender_email`, never both. Script `0015_add_inbound_mail_origin.sql` records the IMAP verdict independently of sender attribution. A null value means there is no recorded verdict. Older messages with only a sender address are shown as external with unknown verification. The existing [`v_message`](#v_message) type still describes collaborator mail.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `sender_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `sender_email` | `VARCHAR(254)` | No |  |  |
|  | `inbound_origin` | `ENUM('verified', 'unverified', 'unverified_identity')` | No | `NULL` | Stored IMAP verdict. `unverified_identity` indicates a known account or the internal domain. The API derives `unknown` for older external messages without a stored verdict. |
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
- Check `message_chk2`: `status = 'sent' = (sent_at is not null)`.
- Check `message_chk3`: `sender_id is null <> (sender_email is null)`.

### `v_message`

A view with every column of [`message`](#message) plus its type: `external` if it has no sender account, or if the sender or a recipient is a collaborator; `internal` if not.

| Extra column | Type | Required |
|---|---|---|
| `type` | `VARCHAR(8)` | Yes |

### `message_recipient`

Not used by the API (see [`message`](#message)).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
| FK | `message_id` | `BIGINT` | Yes |  | [`message`](#message)`.id` |
| FK | `user_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `type` | `ENUM('to', 'cc')` | Yes | `'to'` |  |
|  | `read_at` | `DATETIME` | No |  |  |
|  | `archived` | `TINYINT(1)` | Yes | `0` |  |

- Unique key `uq_message_recipient_user` (`message_id`, `user_id`).
- Foreign key `fk_message_recipient_message_id`: (`message_id`) → `message` (`id`), on delete: cascade.
- Foreign key `fk_message_recipient_user_id`: (`user_id`) → `app_user` (`id`).
- Index `fk_message_recipient_user_id` (`user_id`).

### `message_attachment`

Not used by the API (see [`message`](#message)).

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

The amounts are not stored: [`v_customer_order`](#v_customer_order) adds up the lines. An order can leave in several packages: each one is a [`shipment`](#shipment) with its `order_id`, which has no unique key.

Script `0012_add_order_states.sql` adds the states the PO approved on 2026-12-17 (`in_preparation`, `prepared`, `shipped`, `out_for_delivery`, `received`, `problem`) after the current ones. The API still writes only the first five until it moves to the new states.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `number` | `VARCHAR(20)` | Yes |  |  |
| FK | `origin_pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
| FK | `destination_pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
|  | `order_date` | `DATE` | Yes |  |  |
|  | `channel` | `ENUM('phone', 'email', 'web')` | Yes |  |  |
|  | `status` | `ENUM('registered', 'in_logistics', 'delivered', 'cancelled', 'returned', 'in_preparation', 'prepared', 'shipped', 'out_for_delivery', 'received', 'problem')` | Yes | `'registered'` |  |
| FK | `handled_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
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
- Foreign key `fk_order_origin_point`: (`origin_pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_order_destination_point`: (`destination_pickup_point_id`) → `pickup_point` (`id`).
- Check `order_distinct_points`: the points differ when both are set.
- Check `customer_order_chk1`: `channel = 'web' or handled_by is not null`.

### `v_customer_order`

A view with every column of [`customer_order`](#customer_order) plus its amounts, added up from [`order_line`](#order_line). VAT is rounded once for each rate.

| Extra column | Type | Required |
|---|---|---|
| `base_cents` | `BIGINT` | Yes |
| `tax_cents` | `BIGINT` | Yes |
| `total_cents` | `BIGINT` | Yes |

### `order_line`

A sale of a marketplace product keeps its agreement in `agreement_id`, which a trigger fills in, and the payout it was paid in. [`v_order_line`](#v_order_line) gives the seller and the commission.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `order_id` | `INT` | Yes |  | [`customer_order`](#customer_order)`.id` |
| FK | `product_id` | `INT` | Yes |  | [`product`](#product)`.id` |
|  | `quantity` | `INT` | Yes |  |  |
|  | `unit_price_cents` | `INT` | Yes |  |  |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes |  |  |
| FK | `agreement_id` | `INT` | No |  | [`sales_agreement`](#sales_agreement)`.id` |
| FK | `payout_id` | `INT` | No |  | [`seller_payout`](#seller_payout)`.id` |

- Foreign key `fk_order_line_agreement_id`: (`agreement_id`) → `sales_agreement` (`id`).
- Foreign key `fk_order_line_order_id`: (`order_id`) → `customer_order` (`id`).
- Foreign key `fk_order_line_payout_id`: (`payout_id`) → `seller_payout` (`id`).
- Foreign key `fk_order_line_product_id`: (`product_id`) → `product` (`id`).
- Index `fk_order_line_agreement_id` (`agreement_id`).
- Index `fk_order_line_order_id` (`order_id`).
- Index `fk_order_line_payout_id` (`payout_id`).
- Index `fk_order_line_product_id` (`product_id`).
- Check `order_line_chk1`: `quantity > 0`.
- Check `order_line_chk2`: `unit_price_cents >= 0`.
- Check `order_line_chk3`: `payout_id is null or agreement_id is not null`.

### `v_order_line`

A view with every column of [`order_line`](#order_line) plus the seller and the commission of its agreement.

| Extra column | Type | Required |
|---|---|---|
| `collaborator_id` | `INT` | No |
| `commission_pct` | `DECIMAL(5,2)` | No |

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

The opening hours are in [`pickup_point_hours`](#pickup_point_hours). The point of an outside collaborator has `collaborator_id` and no tax ID or user of its own: they are the ones of the [`collaborator`](#collaborator).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `code` | `VARCHAR(32)` | No |  | Unique code, existing rows receive `P-<id>` (0025). |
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
|  | `capacity` | `INT` | No |  |  |
|  | `commission_pct` | `DECIMAL(5,2)` | Yes | `0.00` |  |
|  | `last_shipment_number` | `INT` | Yes | `0` | The last `point_number` given at this point. Script `0024_add_shipment_point_number.sql` |
| UQ, FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
| FK | `collaborator_id` | `INT` | No |  | [`collaborator`](#collaborator)`.id` |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
| FK | `created_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_pickup_point_code` (`code`).
- Unique key `uq_pickup_point_user_id` (`user_id`).
- Foreign key `fk_pickup_point_collaborator_id`: (`collaborator_id`) → `collaborator` (`id`).
- Foreign key `fk_pickup_point_created_by`: (`created_by`) → `app_user` (`id`).
- Foreign key `fk_pickup_point_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `fk_pickup_point_collaborator_id` (`collaborator_id`).
- Index `fk_pickup_point_created_by` (`created_by`).
- Check `pickup_point_chk1`: `commission_pct between 0 and 100`.
- Check `pickup_point_chk2`: `collaborator_id is null or type = 'external' and tax_id is null`.
- Check `pickup_point_chk3`: `capacity is null or capacity > 0`.
- Check `pickup_point_chk4`: `latitude between -90 and 90 and longitude between -180 and 180`.
- Check `pickup_point_chk5`: `postal_code regexp '^[0-9]{5}$'`.

### `v_pickup_point_counters`

Added by `0025_add_evaluation_schema.sql` (#547). Every pickup point has a row, including those with no activity. Counts are derived on each read and each order contributes once even if it has several shipments. `in_logistics` may mean payment only, so it does not count as a physical pickup.

| Column | Type | Meaning |
|---|---|---|
| `pickup_point_id` | `INT` | Pickup point ID |
| `shipments` | `BIGINT` | Shipments assigned to this point |
| `orders_delivered` | `BIGINT` | Orders with this destination in `delivered` or `received` |
| `orders_picked_up` | `BIGINT` | Orders with this origin in `shipped`, `out_for_delivery`, `delivered` or `received` |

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
- Check `warehouse_chk1`: `latitude is null = (longitude is null) and (latitude is null or latitude between -90 and 90 and longitude between -180 and 180)`.
- Check `warehouse_chk2`: `postal_code regexp '^[0-9]{5}$'`.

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

Script `0026_add_shipment_collection_and_product_dimensions.sql` (#587) separates the collection at the sender or drop-off point from the delivery point (`pickup_point_id`). It copies legacy prepaid drop-off points using the reception record or a first Redsys payment. The former reference stays temporarily for compatibility with the deployed API. Issue #588 switches the API to the new fields and coordinates clearing redundant legacy references before release. The new sender location is optional for existing records.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `tracking_code` | `VARCHAR(20)` | Yes |  |  |
| UQ | `qr_code` | `VARCHAR(64)` | Yes |  |  |
| FK | `customer_id` | `INT` | Yes |  | [`customer`](#customer)`.id` |
|  | `order_id` | `INT` | No |  |  |
|  | `original_shipment_id` | `INT` | No |  |  |
|  | `is_return` | `TINYINT(1)` | No | `generated: original_shipment_id is not null` |  |
| FK | `rate_id` | `INT` | Yes |  | [`rate`](#rate)`.id` |
|  | `sender_name` | `VARCHAR(150)` | Yes |  |  |
|  | `sender_address` | `VARCHAR(200)` | Yes |  |  |
|  | `sender_postal_code` | `CHAR(5)` | No |  |  |
|  | `sender_city` | `VARCHAR(80)` | No |  |  |
|  | `sender_latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `sender_longitude` | `DECIMAL(9,6)` | No |  |  |
|  | `collect_at_sender` | `TINYINT(1)` | Yes | `0` | Collect from the sender address. |
| FK | `drop_off_pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id`, the drop-off point. |
|  | `recipient_name` | `VARCHAR(150)` | Yes |  |  |
|  | `recipient_email` | `VARCHAR(150)` | No |  |  |
|  | `recipient_phone` | `VARCHAR(20)` | No |  |  |
|  | `recipient_address` | `VARCHAR(200)` | Yes |  |  |
|  | `recipient_postal_code` | `CHAR(5)` | Yes |  |  |
|  | `recipient_city` | `VARCHAR(80)` | Yes |  |  |
|  | `destination_latitude` | `DECIMAL(9,6)` | No |  |  |
|  | `destination_longitude` | `DECIMAL(9,6)` | No |  |  |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id`, the delivery point after the #588 cutover. |
|  | `point_number` | `INT` | No |  | 1, 2, 3... at each pickup point; NULL without a point. Script `0024_add_shipment_point_number.sql` |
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
- Unique key `uq_shipment_point_number` (`pickup_point_id`, `point_number`).
- Unique key `uq_shipment_qr_code` (`qr_code`).
- Unique key `uq_shipment_tracking_code` (`tracking_code`).
- Foreign key `fk_shipment_created_by`: (`created_by`) → `app_user` (`id`), on delete: set null.
- Foreign key `fk_shipment_customer_id`: (`customer_id`) → `customer` (`id`).
- Foreign key `fk_shipment_order_customer`: (`order_id`, `customer_id`) → `customer_order` (`id`, `customer_id`).
- Foreign key `fk_shipment_original_customer`: (`original_shipment_id`, `customer_id`) → `shipment` (`id`, `customer_id`).
- Foreign key `fk_shipment_drop_off_point`: (`drop_off_pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_shipment_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`), on delete: set null.
- Foreign key `fk_shipment_rate_id`: (`rate_id`) → `rate` (`id`).
- Foreign key `fk_shipment_sector_id`: (`sector_id`) → `warehouse_sector` (`id`), on delete: set null.
- Foreign key `fk_shipment_suggested_vehicle_id`: (`suggested_vehicle_id`) → `vehicle` (`id`), on delete: set null.
- Index `fk_shipment_created_by` (`created_by`).
- Index `fk_shipment_customer_id` (`customer_id`).
- Index `fk_shipment_order_customer` (`order_id`, `customer_id`).
- Index `fk_shipment_original_customer` (`original_shipment_id`, `customer_id`).
- Index `fk_shipment_drop_off_point` (`drop_off_pickup_point_id`).
- Index `fk_shipment_pickup_point_id` (`pickup_point_id`).
- Index `fk_shipment_rate_id` (`rate_id`).
- Index `fk_shipment_sector_id` (`sector_id`).
- Index `fk_shipment_suggested_vehicle_id` (`suggested_vehicle_id`).
- Check `shipment_chk1`: `weight_g > 0`.
- Check `shipment_chk2`: `amount_cents >= 0`.
- Check `shipment_chk3`: `destination_latitude is null = (destination_longitude is null) and (destination_latitude is null or destination_latitude between -90 and 90 and destination_longitude between -180 and 180)`.
- Check `shipment_chk4`: `recipient_postal_code regexp '^[0-9]{5}$'`.
- Check `shipment_collection_chk`: `collect_at_sender` is 0 or 1, and collection at the sender excludes a drop-off point.
- Check `shipment_sender_postcode_chk`: the sender postal code is NULL or has five digits.
- Check `shipment_sender_coordinates_chk`: sender coordinates are both NULL or both valid and within range.

### `shipment_reception`

What a pickup point records when it receives a prepaid parcel: the weight and size it measured, next to the quoted ones in [`shipment`](#shipment), and, if the price changes, the new price and the customer's decision. One row per shipment; without a row the parcel is still awaiting drop-off. `customer_decision` is NULL when the price did not change. The payment of the difference is a second instalment in [`payment`](#payment) (`shipment_id` and `installment_number` 2). Script `0020_create_shipment_reception.sql` creates it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
| FK | `pickup_point_id` | `INT` | Yes |  | [`pickup_point`](#pickup_point)`.id` |
| FK | `received_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `received_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `measured_weight_g` | `INT` | Yes |  |  |
|  | `measured_length_cm` | `SMALLINT` | No |  |  |
|  | `measured_width_cm` | `SMALLINT` | No |  |  |
|  | `measured_height_cm` | `SMALLINT` | No |  |  |
|  | `recalculated_amount_cents` | `INT` | No |  |  |
|  | `customer_decision` | `ENUM('pending', 'accepted', 'rejected')` | No |  |  |
|  | `decided_at` | `DATETIME` | No |  |  |

- Foreign key `fk_shipment_reception_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_shipment_reception_received_by`: (`received_by`) → `app_user` (`id`), on delete: set null.
- Foreign key `fk_shipment_reception_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Check `shipment_reception_chk1`: `measured_weight_g > 0`.
- Check `shipment_reception_chk2`: each measured length, width and height is null or greater than 0.
- Check `shipment_reception_chk3`: `recalculated_amount_cents is null or recalculated_amount_cents >= 0`.
- Check `shipment_reception_chk4`: `recalculated_amount_cents is null = (customer_decision is null)`.
- Check `shipment_reception_chk5`: `customer_decision in ('accepted', 'rejected') = (decided_at is not null)`.

### `v_shipment`

A view with every column of [`shipment`](#shipment) plus its current status, taken from [`shipment_status_history`](#shipment_status_history), and the estimated time of its last stop. Read the status of a shipment from here. Script 0026 appends `point_number` and the six collection and sender location columns while preserving the previous column order.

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
- Foreign key `fk_shipment_status_history_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Foreign key `fk_shipment_status_history_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `fk_shipment_status_history_user_id` (`user_id`).
- Index `idx_shipment_status_history_time` (`shipment_id`, `changed_at`).
- Check `shipment_status_history_chk1`: `sequence > 0`.
- Check `shipment_status_history_chk2`: `latitude is null = (longitude is null) and (latitude is null or latitude between -90 and 90 and longitude between -180 and 180)`.

### `payment`

`active_key` with its unique keys allows one pending or collected payment per invoice or shipment instalment, and one per store order. Script `0009_link_payments_to_store_orders.sql` adds the store order target.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `invoice_id` | `INT` | No |  | [`invoice`](#invoice)`.id` |
| FK | `shipment_id` | `INT` | No |  | [`shipment`](#shipment)`.id` |
| FK | `order_id` | `INT` | No |  | [`customer_order`](#customer_order)`.id` |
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
- Unique key `uq_payment_order_active` (`order_id`, `active_key`).
- Unique key `uq_payment_redsys_reference` (`redsys_reference`).
- Unique key `uq_payment_shipment_installment` (`shipment_id`, `installment_number`, `active_key`).
- Foreign key `fk_payment_invoice_id`: (`invoice_id`) → `invoice` (`id`).
- Foreign key `fk_payment_order_id`: (`order_id`) → `customer_order` (`id`).
- Foreign key `fk_payment_recorded_by`: (`recorded_by`) → `app_user` (`id`), on delete: set null.
- Foreign key `fk_payment_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_payment_recorded_by` (`recorded_by`).
- Check `payment_chk1`: exactly one of `invoice_id`, `shipment_id` or `order_id` is set.
- Check `payment_chk2`: `amount_cents >= 0`.
- Check `payment_chk3`: `installment_number between 1 and 3`.
- Check `payment_chk4`: `status in ('collected','refunded') = (paid_at is not null)`.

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

The driving licence each type of vehicle needs. Script `0025_add_evaluation_schema.sql` adds the `minivan` type with licence B.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `type` | `ENUM('motorbike', 'van', 'truck', 'minivan')` | Yes |  |  |
|  | `required_license` | `ENUM('A', 'B', 'C')` | Yes |  |  |

### `vehicle_model`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `make` | `VARCHAR(80)` | Yes |  |  |
|  | `model` | `VARCHAR(80)` | Yes |  |  |

- Unique key `uq_vehicle_model` (`make`, `model`).

### `vehicle`

The make and model are in [`vehicle_model`](#vehicle_model) and the licence in [`vehicle_type`](#vehicle_type). [`v_vehicle`](#v_vehicle) joins them. A vehicle has a single base (`warehouse_id`). The migration assigns existing vehicles to the first active warehouse, or the first warehouse if none is active. The field stays nullable during the API transition; new API code must supply it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ | `plate_number` | `VARCHAR(10)` | Yes |  |  |
| FK | `type` | `ENUM('motorbike', 'van', 'truck', 'minivan')` | Yes |  | [`vehicle_type`](#vehicle_type)`.type` |
| FK | `model_id` | `INT` | No |  | [`vehicle_model`](#vehicle_model)`.id` |
| FK | `warehouse_id` | `INT` | No |  | [`warehouse`](#warehouse)`.id` |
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
- Foreign key `fk_vehicle_warehouse_id`: (`warehouse_id`) → `warehouse` (`id`).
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
- Check `driver_chk1`: `available = 0 or unavailable_reason is null`.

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
| UQ | `code` | `VARCHAR(32)` | No |  | Unique code, existing rows receive `R-<id>` (0025). |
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

- Unique key `uq_route_code` (`code`).
- Unique key `uq_route_open_assignment` (`assignment_id`, `open_key`).
- Foreign key `fk_route_assignment_id`: (`assignment_id`) → `vehicle_assignment` (`id`).
- Foreign key `fk_route_confirmed_by`: (`confirmed_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_route_confirmed_by` (`confirmed_by`).
- Check `route_chk1`: `deviation_threshold_m > 0`.
- Check `route_chk2`: `finished_at is null or started_at is not null and finished_at >= started_at`.
- Check `route_chk3`: `status in ('proposed','confirmed') and started_at is null and finished_at is null or status = 'in_progress' and started_at is not null and finished_at is null or status = 'closed' and started_at is null = (finished_at is null)`.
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
- Check `route_stop_chk3`: `status <> 'pending' or actual_time is null`.

### `delivery`

The time, the place and who recorded it are not stored here: they are in the `delivered` row of [`shipment_status_history`](#shipment_status_history), and [`v_delivery`](#v_delivery) exposes them. `id_number_valid` is worked out from the letter of the DNI or NIE.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| UQ, FK | `shipment_id` | `INT` | Yes |  | [`shipment`](#shipment)`.id` |
| FK | `driver_id` | `INT` | No |  | [`driver`](#driver)`.id` |
| FK | `pickup_point_id` | `INT` | No |  | [`pickup_point`](#pickup_point)`.id` |
|  | `receiver_name` | `VARCHAR(150)` | Yes |  |  |
|  | `receiver_id_number` | `VARCHAR(9)` | Yes |  |  |
|  | `id_number_valid` | `TINYINT(1)` | No | `generated: receiver_id_number regexp '^[0-9XYZ][0-9]{7}[A-Z]$' and substr('TRWAGMYFPDXBNJZSQVHLCKE',cast(concat(case left(receiver_id_number,1) when 'X' then '0' when 'Y' then '1' when 'Z' then '2' else left(receiver_id_number,1) end,substr(receiver_id_number,2,7)) as unsigned) MOD 23 + 1,1) = right(receiver_id_number,1)` |  |
|  | `signature_path` | `VARCHAR(255)` | Yes |  |  |
|  | `pin_verified` | `TINYINT(1)` | No |  |  |

- Unique key `uq_delivery_shipment_id` (`shipment_id`).
- Foreign key `fk_delivery_driver_id`: (`driver_id`) → `driver` (`id`).
- Foreign key `fk_delivery_pickup_point_id`: (`pickup_point_id`) → `pickup_point` (`id`).
- Foreign key `fk_delivery_shipment_id`: (`shipment_id`) → `shipment` (`id`).
- Index `fk_delivery_driver_id` (`driver_id`).
- Index `fk_delivery_pickup_point_id` (`pickup_point_id`).
- Check `delivery_chk1`: `driver_id is null <> (pickup_point_id is null)`.
- Written when the receiver of a parcel shows a DNI or NIE and signs (APP-03, PO, December 21, 2026). The receiver is not asked for a name, so `receiver_name` keeps the shipment's `recipient_name`. `signature_path` holds the storage key of the signature's JPEG, kept with the documents. The PIN is out of scope: `pin_verified` stays empty, and the trigger that asks for the PIN only stops shipments with a `pin_hash`, which the API never sets.

### `v_delivery`

A view with every column of [`delivery`](#delivery) plus when and where it was delivered and who recorded it, taken from the last `delivered` row of [`shipment_status_history`](#shipment_status_history).

| Extra column | Type | Required |
|---|---|---|
| `delivered_at` | `DATETIME` | No |
| `latitude` | `DECIMAL(9,6)` | No |
| `longitude` | `DECIMAL(9,6)` | No |
| `recorded_by` | `INT` | No |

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
- Check `vehicle_incident_chk3`: `latitude is null = (longitude is null) and (latitude is null or latitude between -90 and 90 and longitude between -180 and 180)`.
- Check `vehicle_incident_chk4`: `status = 'resolved' = (resolved_at is not null)`.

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
- Check `vehicle_position_chk2`: `latitude between -90 and 90 and longitude between -180 and 180`.

### `v_vehicle_position`

A view with every column of [`vehicle_position`](#vehicle_position) with the vehicle taken from the route when the position belongs to one.

| Extra column | Type | Required |
|---|---|---|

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
- Check `vehicle_maintenance_chk3`: `status = 'completed' = (end_date is not null)`.
- Check `vehicle_maintenance_chk4`: `(end_date is null or end_date >= start_date) and (expected_end_date is null or expected_end_date >= start_date)`.
- Check `vehicle_maintenance_chk5`: `mileage is null or mileage >= 0`.

### `v_vehicle_maintenance`

A view with every column of [`vehicle_maintenance`](#vehicle_maintenance) with the vehicle taken from the incident, or from its route, when the maintenance comes from one.

| Extra column | Type | Required |
|---|---|---|

### `folder`

`parent_key` with its unique key stops two folders with the same name in the same place. A subfolder has the department of its parent.

A folder with `drive_owner_id` belongs to that employee's private drive, and so does every folder inside it; the root of the drive is a top-level folder named after the owner's email. Folders without it are the shared drives of departments and the company. `trashed_at` and `trashed_by` say when and by whom a folder went to the trash. Pending: these three columns are added by `docs/database/0019_add_drives_and_trash.sql` (#427), not yet run on the shared database.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(150)` | Yes |  |  |
| FK | `parent_folder_id` | `INT` | No |  | [`folder`](#folder)`.id` |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
| FK | `customer_id` | `INT` | No |  | [`customer`](#customer)`.id` |
| FK | `owner_id` | `INT` | Yes |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `parent_key` | `INT` | No | `generated: ifnull(parent_folder_id,0)` |  |
| FK | `drive_owner_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `trashed_at` | `DATETIME` | No |  |  |
| FK | `trashed_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |

- Unique key `uq_folder_name` (`parent_key`, `name`).
- Unique key `uq_folder_parent_name` (`parent_folder_id`, `name`).
- Foreign key `fk_folder_customer_id`: (`customer_id`) → `customer` (`id`), on delete: set null.
- Foreign key `fk_folder_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Foreign key `fk_folder_owner_id`: (`owner_id`) → `app_user` (`id`).
- Foreign key `fk_folder_parent_folder_id`: (`parent_folder_id`) → `folder` (`id`).
- Index `fk_folder_customer_id` (`customer_id`).
- Index `fk_folder_department_id` (`department_id`).
- Index `fk_folder_owner_id` (`owner_id`).
- Foreign key `fk_folder_drive_owner_id`: (`drive_owner_id`) → `app_user` (`id`).
- Foreign key `fk_folder_trashed_by`: (`trashed_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_folder_drive_owner_id` (`drive_owner_id`).
- Index `fk_folder_trashed_by` (`trashed_by`).

### `folder_permission`

Folder creation and deletion also require the `folders.manage` code in the
permission catalogue. The catalogue entry is installed by the database team's
script `docs/database/0001_add_folder_management_permission.sql`. It grants
the permission to no role by default. Script `0025_add_evaluation_schema.sql` adds `owner` to the four role and scoped file permission tables. Its API enforcement is tracked in #550.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `folder_id` | `INT` | Yes |  | [`folder`](#folder)`.id` |
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
|  | `access_level` | `ENUM('view', 'edit', 'owner')` | Yes | `'view'` |  |

- Primary key over (`folder_id`, `role_id`).
- Foreign key `fk_folder_permission_folder_id`: (`folder_id`) → `folder` (`id`), on delete: cascade.
- Foreign key `fk_folder_permission_role_id`: (`role_id`) → `role` (`id`), on delete: cascade.
- Index `fk_folder_permission_role_id` (`role_id`).

### `folder_grant`

Pending: added by `docs/database/0018_add_document_grants.sql` (#406), not yet run on the shared database.

Access to a folder for one person, everyone in a department or everyone in the company, next to the role grants of `folder_permission`. The highest level any of them gives wins. `scope` says which column is set: `user` sets `user_id`, `department` sets `department_id`, and `company` sets neither and means every active employee. A grant here also opens a folder of another department. The API replaces the whole list of a folder at once and never writes the same grantee twice.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `folder_id` | `INT` | Yes |  | [`folder`](#folder)`.id` |
|  | `scope` | `ENUM('user', 'department', 'company')` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `access_level` | `ENUM('view', 'edit', 'owner')` | Yes | `'view'` |  |

- Check `chk_folder_grant_scope`: `user` has only `user_id`, `department` only `department_id`, `company` neither.
- Foreign key `fk_folder_grant_folder_id`: (`folder_id`) → `folder` (`id`), on delete: cascade.
- Foreign key `fk_folder_grant_user_id`: (`user_id`) → `app_user` (`id`), on delete: cascade.
- Foreign key `fk_folder_grant_department_id`: (`department_id`) → `department` (`id`), on delete: cascade.
- Index `fk_folder_grant_folder_id` (`folder_id`).
- Index `fk_folder_grant_user_id` (`user_id`).
- Index `fk_folder_grant_department_id` (`department_id`).

### `document`

`trashed_at` and `trashed_by` say when and by whom a file went to the trash; seven days later the API sets `active` to 0. Pending: both columns are added by `docs/database/0019_add_drives_and_trash.sql` (#427), not yet run on the shared database.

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
|  | `trashed_at` | `DATETIME` | No |  |  |
| FK | `trashed_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |

- Foreign key `fk_document_folder_id`: (`folder_id`) → `folder` (`id`).
- Foreign key `fk_document_order_id`: (`order_id`) → `customer_order` (`id`), on delete: set null.
- Foreign key `fk_document_owner_id`: (`owner_id`) → `app_user` (`id`).
- Foreign key `fk_document_shipment_id`: (`shipment_id`) → `shipment` (`id`), on delete: set null.
- Index `fk_document_folder_id` (`folder_id`).
- Index `fk_document_order_id` (`order_id`).
- Index `fk_document_owner_id` (`owner_id`).
- Index `fk_document_shipment_id` (`shipment_id`).
- Foreign key `fk_document_trashed_by`: (`trashed_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_document_trashed_by` (`trashed_by`).

### `document_permission`

The permissions of a single document. Without rows here or in [`document_grant`](#document_grant), the document uses those of its folder. A role named here cannot be deleted: losing the last row would return the document to the permissions of its folder.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `document_id` | `INT` | Yes |  | [`document`](#document)`.id` |
| PK, FK | `role_id` | `INT` | Yes |  | [`role`](#role)`.id` |
|  | `access_level` | `ENUM('view', 'edit', 'owner')` | Yes | `'view'` |  |

- Primary key over (`document_id`, `role_id`).
- Foreign key `fk_document_permission_document_id`: (`document_id`) → `document` (`id`), on delete: cascade.
- Foreign key `fk_document_permission_role_id`: (`role_id`) → `role` (`id`).
- Index `fk_document_permission_role_id` (`role_id`).

### `document_grant`

Pending: added by `docs/database/0018_add_document_grants.sql` (#406), not yet run on the shared database.

Access to a document for one person, everyone in a department or everyone in the company, next to the role grants of `document_permission`. The highest level any of them gives wins. `scope` says which column is set: `user` sets `user_id`, `department` sets `department_id`, and `company` sets neither and means every active employee. It also opens a file shared on its own, without its folder (#427). The API replaces the whole list of a document at once and never writes the same grantee twice.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `document_id` | `INT` | Yes |  | [`document`](#document)`.id` |
|  | `scope` | `ENUM('user', 'department', 'company')` | Yes |  |  |
| FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `access_level` | `ENUM('view', 'edit', 'owner')` | Yes | `'view'` |  |

- Check `chk_document_grant_scope`: `user` has only `user_id`, `department` only `department_id`, `company` neither.
- Foreign key `fk_document_grant_document_id`: (`document_id`) → `document` (`id`), on delete: cascade.
- Foreign key `fk_document_grant_user_id`: (`user_id`) → `app_user` (`id`), on delete: cascade.
- Foreign key `fk_document_grant_department_id`: (`department_id`) → `department` (`id`), on delete: cascade.
- Index `fk_document_grant_document_id` (`document_id`).
- Index `fk_document_grant_user_id` (`user_id`).
- Index `fk_document_grant_department_id` (`department_id`).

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
- Check `complaint_chk2`: `status in ('resolved','rejected') = (closed_at is not null)`.

### `alert`

The notifications of the web are the rows of this table: there is no separate one. `is_read` is shared, so an alert for a department is read for everyone once one person reads it. To keep it per person, the API adds one alert for each user.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `BIGINT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('low_stock', 'non_payment', 'pending_invoice', 'route_deviation', 'invalid_id', 'delivery_cancellation', 'pending_return', 'data_modified', 'vehicle_breakdown', 'vehicle_stopped', 'vehicle_service_due', 'logistics_application', 'sales_negotiation')` | Yes |  |  |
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

An outside person or company that works with amaSón. `user_id` is unique, so a company has one user account, not several. [`v_collaborator`](#v_collaborator) says what it is approved for.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `type` | `ENUM('individual', 'company')` | Yes |  |  |
| UQ | `tax_id` | `VARCHAR(15)` | Yes |  |  |
|  | `legal_name` | `VARCHAR(150)` | Yes |  |  |
|  | `trade_name` | `VARCHAR(150)` | No |  |  |
|  | `email` | `VARCHAR(150)` | No |  |  |
|  | `phone` | `VARCHAR(20)` | No |  |  |
|  | `address` | `VARCHAR(200)` | No |  |  |
|  | `postal_code` | `CHAR(5)` | No |  |  |
|  | `city` | `VARCHAR(80)` | No |  |  |
|  | `iban` | `VARCHAR(34)` | No |  |  |
| UQ, FK | `user_id` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_collaborator_tax_id` (`tax_id`).
- Unique key `uq_collaborator_user_id` (`user_id`).
- Foreign key `fk_collaborator_user_id`: (`user_id`) → `app_user` (`id`), on delete: set null.
- Index `idx_collaborator_legal_name` (`legal_name`).
- Check `collaborator_chk1`: `iban is null or char_length(iban) between 15 and 34`.

### `v_collaborator`

A view with every column of [`collaborator`](#collaborator) plus what it can do now: driver or pickup point with an approved application, and seller with an agreement in force. All three are 0 if the collaborator is not active.

| Extra column | Type | Required |
|---|---|---|
| `is_driver` | `INT` | Yes |
| `is_pickup_point` | `INT` | Yes |
| `is_seller` | `INT` | Yes |

### `logistics_application`

A request to work as a driver or as a pickup point. `open_key` with its unique key allows one pending or approved application for each service. A pickup point application also gives its capacity and its opening hours, in [`logistics_application_hours`](#logistics_application_hours) (script `0014_add_pickup_point_application_details.sql`).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `collaborator_id` | `INT` | Yes |  | [`collaborator`](#collaborator)`.id` |
|  | `service` | `ENUM('driver', 'pickup_point')` | Yes |  |  |
|  | `status` | `ENUM('pending', 'approved', 'rejected', 'revoked')` | Yes | `'pending'` |  |
|  | `requested_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
| FK | `reviewed_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `reviewed_at` | `DATETIME` | No |  |  |
|  | `reason` | `VARCHAR(255)` | No |  |  |
|  | `capacity` | `INT` | No |  |  |
|  | `open_key` | `TINYINT` | No | `generated: if(status in ('pending','approved'),1,NULL)` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_logistics_application_open` (`collaborator_id`, `service`, `open_key`).
- Foreign key `fk_logistics_application_collaborator_id`: (`collaborator_id`) → `collaborator` (`id`).
- Foreign key `fk_logistics_application_reviewed_by`: (`reviewed_by`) → `app_user` (`id`).
- Index `fk_logistics_application_reviewed_by` (`reviewed_by`).
- Index `idx_logistics_application_status` (`status`, `requested_at`).
- Check `logistics_application_chk1`: `status = 'pending' = (reviewed_by is null) and status = 'pending' = (reviewed_at is null)`.
- Check `logistics_application_chk2`: `status not in ('rejected','revoked') or reason is not null`.
- Check `logistics_application_chk3`: `capacity is null or service = 'pickup_point' and capacity > 0`.

### `logistics_application_hours`

The opening hours a shop gives when it applies to be a pickup point, with the same shape as [`pickup_point_hours`](#pickup_point_hours), so approving the application can copy them to the new point. One row per day and time range; `weekday` goes from 1 (Monday) to 7 (Sunday). A check cannot read another table, so the API makes sure the application is for `pickup_point`. Script `0014_add_pickup_point_application_details.sql` creates it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `application_id` | `INT` | Yes |  | [`logistics_application`](#logistics_application)`.id` |
| PK | `weekday` | `TINYINT` | Yes |  |  |
| PK | `opens_at` | `TIME` | Yes |  |  |
|  | `closes_at` | `TIME` | Yes |  |  |

- Primary key over (`application_id`, `weekday`, `opens_at`).
- Foreign key `fk_logistics_application_hours_application_id`: (`application_id`) → `logistics_application` (`id`), on delete: cascade.
- Check `logistics_application_hours_chk1`: `weekday between 1 and 7`.
- Check `logistics_application_hours_chk2`: `closes_at > opens_at`.

### `seller_application`

A request to sell in the marketplace, which administration validates before negotiating a [`sales_agreement`](#sales_agreement). `open_key` with its unique key allows one pending or approved application for each collaborator; a rejected one can be followed by a new one. Once approved, what the seller may do depends on its agreement. Script `0013_create_seller_application.sql` creates it.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `collaborator_id` | `INT` | Yes |  | [`collaborator`](#collaborator)`.id` |
|  | `status` | `ENUM('pending', 'approved', 'rejected')` | Yes | `'pending'` |  |
|  | `requested_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
| FK | `reviewed_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `reviewed_at` | `DATETIME` | No |  |  |
|  | `reason` | `VARCHAR(255)` | No |  |  |
|  | `open_key` | `TINYINT` | No | `generated: if(status in ('pending','approved'),1,NULL)` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_seller_application_open` (`collaborator_id`, `open_key`).
- Foreign key `fk_seller_application_collaborator_id`: (`collaborator_id`) → `collaborator` (`id`).
- Foreign key `fk_seller_application_reviewed_by`: (`reviewed_by`) → `app_user` (`id`).
- Index `fk_seller_application_reviewed_by` (`reviewed_by`).
- Index `idx_seller_application_status` (`status`, `requested_at`).
- Check `seller_application_chk1`: `status = 'pending' = (reviewed_by is null) and status = 'pending' = (reviewed_at is null)`.
- Check `seller_application_chk2`: `status <> 'rejected' or reason is not null`.

### `sales_agreement`

The commission, the payout day and the start date are not stored here: they are in the accepted proposal of [`sales_negotiation_step`](#sales_negotiation_step), and [`v_sales_agreement`](#v_sales_agreement) exposes them. `current_key` with its unique key allows one agreement in negotiation and one agreed or suspended for each seller.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `collaborator_id` | `INT` | Yes |  | [`collaborator`](#collaborator)`.id` |
|  | `status` | `ENUM('negotiating', 'agreed', 'rejected', 'suspended', 'terminated')` | Yes | `'negotiating'` |  |
|  | `accepted_sequence` | `INT` | No |  |  |
|  | `end_date` | `DATE` | No |  |  |
| FK | `contract_document_id` | `INT` | No |  | [`document`](#document)`.id` |
| FK | `negotiated_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `status_reason` | `VARCHAR(255)` | No |  |  |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `current_key` | `TINYINT` | No | `generated: case when status = 'negotiating' then 1 when status in ('agreed','suspended') then 2 end` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Unique key `uq_sales_agreement_current` (`collaborator_id`, `current_key`).
- Foreign key `fk_sales_agreement_accepted_step`: (`id`, `accepted_sequence`) → `sales_negotiation_step` (`agreement_id`, `sequence`).
- Foreign key `fk_sales_agreement_collaborator_id`: (`collaborator_id`) → `collaborator` (`id`).
- Foreign key `fk_sales_agreement_contract_document_id`: (`contract_document_id`) → `document` (`id`).
- Foreign key `fk_sales_agreement_negotiated_by`: (`negotiated_by`) → `app_user` (`id`).
- Index `fk_sales_agreement_accepted_step` (`id`, `accepted_sequence`).
- Index `fk_sales_agreement_contract_document_id` (`contract_document_id`).
- Index `fk_sales_agreement_negotiated_by` (`negotiated_by`).
- Check `sales_agreement_chk1`: `status in ('negotiating','rejected') = (accepted_sequence is null)`.
- Check `sales_agreement_chk2`: `status in ('negotiating','rejected') or contract_document_id is not null and negotiated_by is not null`.
- Check `sales_agreement_chk3`: `status not in ('rejected','suspended','terminated') or status_reason is not null`.
- Check `sales_agreement_chk4`: `status <> 'terminated' or end_date is not null`.

### `v_sales_agreement`

A view with every column of [`sales_agreement`](#sales_agreement) plus its terms, from the accepted proposal or the last one if none is accepted, and whether it is in force today (UTC).

| Extra column | Type | Required |
|---|---|---|
| `terms_sequence` | `INT` | No |
| `commission_pct` | `DECIMAL(5,2)` | No |
| `payout_day` | `TINYINT` | No |
| `start_date` | `DATE` | No |
| `in_force` | `INT` | No |

### `sales_negotiation_step`

One row per proposal, numbered per agreement by `sequence`. Rows are only added: a trigger rejects any change.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `agreement_id` | `INT` | Yes |  | [`sales_agreement`](#sales_agreement)`.id` |
| PK | `sequence` | `INT` | Yes |  |  |
|  | `proposed_by` | `ENUM('amason', 'collaborator')` | Yes |  |  |
|  | `commission_pct` | `DECIMAL(5,2)` | Yes |  |  |
|  | `payout_day` | `TINYINT` | Yes |  |  |
|  | `start_date` | `DATE` | Yes |  |  |
|  | `comment` | `VARCHAR(500)` | No |  |  |
| FK | `recorded_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Primary key over (`agreement_id`, `sequence`).
- Foreign key `fk_sales_negotiation_step_agreement_id`: (`agreement_id`) → `sales_agreement` (`id`).
- Foreign key `fk_sales_negotiation_step_recorded_by`: (`recorded_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_sales_negotiation_step_recorded_by` (`recorded_by`).
- Check `sales_negotiation_step_chk1`: `sequence > 0`.
- Check `sales_negotiation_step_chk2`: `commission_pct between 0 and 100`.
- Check `sales_negotiation_step_chk3`: `payout_day between 1 and 31`.

### `seller_payout`

A payment to a seller. It groups the [`order_line`](#order_line) rows that point to it, and [`v_seller_payout`](#v_seller_payout) adds up the amounts.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `collaborator_id` | `INT` | Yes |  | [`collaborator`](#collaborator)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |
|  | `paid_at` | `DATETIME` | No |  |  |
| UQ | `transfer_reference` | `VARCHAR(40)` | No |  |  |
| FK | `recorded_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |

- Unique key `uq_seller_payout_transfer_reference` (`transfer_reference`).
- Foreign key `fk_seller_payout_collaborator_id`: (`collaborator_id`) → `collaborator` (`id`).
- Foreign key `fk_seller_payout_recorded_by`: (`recorded_by`) → `app_user` (`id`).
- Index `fk_seller_payout_collaborator_id` (`collaborator_id`).
- Index `fk_seller_payout_recorded_by` (`recorded_by`).
- Check `seller_payout_chk1`: `paid_at is null = (transfer_reference is null) and paid_at is null = (recorded_by is null)`.

### `v_seller_payout`

A view with every column of [`seller_payout`](#seller_payout) plus the sales, the commission and the amount to pay, which is the first minus the second.

| Extra column | Type | Required |
|---|---|---|
| `sales_cents` | `BIGINT` | Yes |
| `commission_cents` | `BIGINT` | Yes |
| `amount_cents` | `BIGINT` | Yes |

## Tables of the Android app

> **Owned by the Android app, not by the API.** These nine tables hold the languages, texts, images and user manual of that app. The specification does not ask for them and the API does not use them. The database team and the app team decide their columns.

### `language`

`default_key` with its unique key allows one default language.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `code` | `CHAR(2)` | Yes |  |  |
| UQ | `name` | `VARCHAR(40)` | Yes |  |  |
|  | `is_default` | `TINYINT(1)` | Yes | `0` |  |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
| UQ | `default_key` | `TINYINT` | No | `generated: if(is_default = 1,1,NULL)` |  |

- Unique key `uq_language_default` (`default_key`).
- Unique key `uq_language_name` (`name`).
- Check `language_chk1`: `is_default = 0 or active = 1`.

### `screen`

The screens that the texts and images belong to.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `app` | `ENUM('common', 'management', 'public', 'store', 'driver', 'manual')` | Yes |  |  |
|  | `code` | `VARCHAR(60)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |

- Unique key `uq_screen_code` (`app`, `code`).

### `text`

A text of a screen. Its content in each language is in [`text_translation`](#text_translation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `screen_id` | `INT` | Yes |  | [`screen`](#screen)`.id` |
|  | `text_key` | `VARCHAR(100)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |

- Unique key `uq_text_key` (`screen_id`, `text_key`).
- Foreign key `fk_text_screen_id`: (`screen_id`) → `screen` (`id`).

### `text_translation`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `text_id` | `INT` | Yes |  | [`text`](#text)`.id` |
| PK, FK | `language_code` | `CHAR(2)` | Yes |  | [`language`](#language)`.code` |
|  | `content` | `TEXT` | Yes |  |  |
| FK | `updated_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Primary key over (`text_id`, `language_code`).
- Foreign key `fk_text_translation_language_code`: (`language_code`) → `language` (`code`).
- Foreign key `fk_text_translation_text_id`: (`text_id`) → `text` (`id`), on delete: cascade.
- Foreign key `fk_text_translation_updated_by`: (`updated_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_text_translation_language_code` (`language_code`).
- Index `fk_text_translation_updated_by` (`updated_by`).
- Check `text_translation_chk1`: `content <> ''`.

### `v_text`

The content of every [`text`](#text) in every active language, or in the default one if it has no translation (`is_fallback`). It leaves out `screen_id` and `description`.

| Extra column | Type | Required |
|---|---|---|
| `app` | `ENUM('common', 'management', 'public', 'store', 'driver', 'manual')` | Yes |
| `screen` | `VARCHAR(60)` | Yes |
| `language_code` | `CHAR(2)` | Yes |
| `content` | `MEDIUMTEXT` | No |
| `is_fallback` | `INT` | Yes |

### `image`

An image of a screen. Its file in each language is in [`image_translation`](#image_translation).

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `screen_id` | `INT` | Yes |  | [`screen`](#screen)`.id` |
|  | `image_key` | `VARCHAR(100)` | Yes |  |  |
|  | `description` | `VARCHAR(255)` | No |  |  |

- Unique key `uq_image_key` (`screen_id`, `image_key`).
- Foreign key `fk_image_screen_id`: (`screen_id`) → `screen` (`id`).

### `image_translation`

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK, FK | `image_id` | `INT` | Yes |  | [`image`](#image)`.id` |
| PK, FK | `language_code` | `CHAR(2)` | Yes |  | [`language`](#language)`.code` |
| FK | `file_id` | `INT` | Yes |  | [`image_file`](#image_file)`.id` |
|  | `alt_text` | `VARCHAR(255)` | Yes |  |  |
| FK | `updated_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `updated_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP` |  |
|  | `row_version` | `INT` | Yes | `0` |  |

- Primary key over (`image_id`, `language_code`).
- Foreign key `fk_image_translation_file_id`: (`file_id`) → `image_file` (`id`).
- Foreign key `fk_image_translation_image_id`: (`image_id`) → `image` (`id`), on delete: cascade.
- Foreign key `fk_image_translation_language_code`: (`language_code`) → `language` (`code`).
- Foreign key `fk_image_translation_updated_by`: (`updated_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_image_translation_file_id` (`file_id`).
- Index `fk_image_translation_language_code` (`language_code`).
- Index `fk_image_translation_updated_by` (`updated_by`).

### `image_file`

The files are stored in the database, up to 5 MB each.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
|  | `name` | `VARCHAR(255)` | Yes |  |  |
|  | `mime_type` | `ENUM('image/png', 'image/jpeg', 'image/webp', 'image/svg+xml')` | Yes |  |  |
|  | `content` | `MEDIUMBLOB` | Yes |  |  |
|  | `size_bytes` | `INT` | No | `generated: octet_length(content)` |  |
| FK | `uploaded_by` | `INT` | No |  | [`app_user`](#app_user)`.id` |
|  | `created_at` | `DATETIME` | Yes | `CURRENT_TIMESTAMP` |  |

- Foreign key `fk_image_file_uploaded_by`: (`uploaded_by`) → `app_user` (`id`), on delete: set null.
- Index `fk_image_file_uploaded_by` (`uploaded_by`).
- Check `image_file_chk1`: `octet_length(content) between 1 and 5242880`.

### `v_image`

The file of every [`image`](#image) in every active language, or in the default one if it has no translation (`is_fallback`). It leaves out `screen_id` and `description`.

| Extra column | Type | Required |
|---|---|---|
| `app` | `ENUM('common', 'management', 'public', 'store', 'driver', 'manual')` | Yes |
| `screen` | `VARCHAR(60)` | Yes |
| `language_code` | `CHAR(2)` | Yes |
| `file_id` | `INT` | No |
| `alt_text` | `VARCHAR(255)` | No |
| `is_fallback` | `INT` | Yes |

### `manual_section`

The sections of the user manual, as a tree ordered by `position`.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `parent_id` | `INT` | No |  | [`manual_section`](#manual_section)`.id` |
|  | `position` | `SMALLINT` | Yes |  |  |
| FK | `title_text_id` | `INT` | Yes |  | [`text`](#text)`.id` |
| FK | `screen_id` | `INT` | No |  | [`screen`](#screen)`.id` |
| FK | `department_id` | `INT` | No |  | [`department`](#department)`.id` |
|  | `active` | `TINYINT(1)` | Yes | `1` |  |
|  | `row_version` | `INT` | Yes | `0` |  |
|  | `root_key` | `INT` | No | `generated: ifnull(parent_id,0)` |  |

- Unique key `uq_manual_section_position` (`root_key`, `position`).
- Foreign key `fk_manual_section_department_id`: (`department_id`) → `department` (`id`), on delete: set null.
- Foreign key `fk_manual_section_parent_id`: (`parent_id`) → `manual_section` (`id`).
- Foreign key `fk_manual_section_screen_id`: (`screen_id`) → `screen` (`id`).
- Foreign key `fk_manual_section_title_text_id`: (`title_text_id`) → `text` (`id`).
- Index `fk_manual_section_department_id` (`department_id`).
- Index `fk_manual_section_parent_id` (`parent_id`).
- Index `fk_manual_section_screen_id` (`screen_id`).
- Index `fk_manual_section_title_text_id` (`title_text_id`).
- Check `manual_section_chk1`: `position > 0`.

### `manual_block`

The content of a section in order: each block is a text or an image.

| Key | Column | Type | Required | Default | References |
|---|---|---|---|---|---|
| PK | `id` | `INT AUTO_INCREMENT` | Yes |  |  |
| FK | `section_id` | `INT` | Yes |  | [`manual_section`](#manual_section)`.id` |
|  | `position` | `SMALLINT` | Yes |  |  |
| FK | `text_id` | `INT` | No |  | [`text`](#text)`.id` |
| FK | `image_id` | `INT` | No |  | [`image`](#image)`.id` |

- Unique key `uq_manual_block_position` (`section_id`, `position`).
- Foreign key `fk_manual_block_image_id`: (`image_id`) → `image` (`id`).
- Foreign key `fk_manual_block_section_id`: (`section_id`) → `manual_section` (`id`), on delete: cascade.
- Foreign key `fk_manual_block_text_id`: (`text_id`) → `text` (`id`).
- Index `fk_manual_block_image_id` (`image_id`).
- Index `fk_manual_block_text_id` (`text_id`).
- Check `manual_block_chk1`: `text_id is null <> (image_id is null)`.
- Check `manual_block_chk2`: `position > 0`.

## Triggers

They reject the change with an error that the application must handle, except the last one, which changes a row.

| Trigger | When | Rejects |
|---|---|---|
| `trg_shipment_sector_insert`, `trg_shipment_sector_update` | A shipment goes into a warehouse sector | The sector is full |
| `trg_delivery_note_customer_insert`, `trg_delivery_note_customer_update` | A delivery note is linked to an invoice | The invoice and the order belong to different customers |
| `trg_customer_order_customer_update` | The customer of an order changes | The order already has a delivery note |
| `trg_delivery_pin_insert` | A delivery is added | The shipment has a PIN and it was not verified |
| `trg_invoice_issued_update` | An invoice changes | Its number, customer, issue date or amounts change, or it loses instalments that have a pending or collected payment |
| `trg_invoice_issued_delete` | An invoice is deleted | Always: void it |
| `trg_payment_invoice_insert`, `trg_payment_invoice_update` | A pending or collected payment of an invoice is added or changes | The invoice is voided, it does not have that instalment, or its payments would be more than its total |
| `trg_payment_collected_delete` | A payment is deleted | It is collected or refunded |
| `trg_folder_parent_insert`, `trg_folder_parent_update` | A folder is added, moved or changes department | Its department is not the one of its parent, it has subfolders and its department changes, or it would be inside itself |
| `trg_pickup_point_collaborator_insert`, `trg_pickup_point_collaborator_update` | The pickup point of a collaborator is added or changes | It has a user of its own, or it is activated and the collaborator has no approved pickup point application |
| `trg_product_collaborator_insert`, `trg_product_collaborator_update` | The product of a seller is added or changes | It has a supplier, or it is added, activated or changes seller and the seller has no agreement in force |
| `trg_order_line_payout_insert` | An order line is added | It already has a payout, or the seller of the product has no agreement in force. It also fills in `agreement_id` |
| `trg_order_line_payout_update` | An order line changes | Its agreement changes, the product of a marketplace sale changes, its payout is already paid, or the payout is of another seller |
| `trg_order_line_payout_delete` | An order line is deleted | Its payout is already paid |
| `trg_sales_agreement_terms_update` | An agreement changes | Its seller or its accepted proposal changes |
| `trg_sales_negotiation_step_insert` | A proposal is added | The agreement is not being negotiated |
| `trg_sales_negotiation_step_update` | A proposal changes | Always: add another one |
| `trg_seller_payout_insert` | A payout is added | It is already marked as paid: its sales go first |
| `trg_seller_payout_update` | A payout changes | It is already paid, its seller changes, or it is paid without sales |
| `trg_shipment_status_history_sector_insert` | A shipment goes out for delivery or is at a pickup point, delivered or cancelled | Nothing: it takes the shipment out of its warehouse sector |

### auth_registration

Authentication owns this table. It records pending and completed customer provisioning requests for #283. Migration `0016_create_auth_registration.sql` creates it.

| Column | Type | Constraints |
|---|---|---|
| `user_id` | `INT` | Primary key. Internal account ID and correlation key. |
| `request_digest` | `BINARY(32)` | Required. SHA-256 digest of normalized registration fields excluding the password. |
| `status` | `ENUM('pending', 'confirmed', 'rejected')` | Required. Defaults to `pending`. |
| `customer_id` | `INT` | Required if and only if the outcome is confirmed. |
| `created_at` | `DATETIME(3)` | Required. Defaults to the database timestamp. |

There are no foreign keys across services. A rejection releases the reserved account while the caller can still read the outcome.

### auth_customer_access

Authentication owns this projection for #283. Migration `0017_create_auth_customer_access.sql` creates it. No links to business tables are used on the authentication service.

| Column | Type | Constraints |
|---|---|---|
| `user_id` | `INT` | Primary key, the authentication user ID. |
| `customer_active` | `BOOLEAN` | Required. Defaults to false. |
| `driver` | `BOOLEAN` | Required. Defaults to false. |
| `pickup_point` | `BOOLEAN` | Required. Defaults to false. |
| `seller` | `BOOLEAN` | Required. Defaults to false. |
| `event_id` | `BIGINT UNSIGNED` | Latest snapshot event applied. Defaults to zero before the first snapshot. |
