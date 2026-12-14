# Provisional data model

This is the team's entity-relationship model for amasOn, transcribed from the ER diagram (`amason_modelo_ER.pdf`) and translated to English.

> **Provisional.** The final database is MariaDB and its tables come from the other team. Until they arrive, the team uses these tables with the `dev_` prefix to tell them apart: the table `user` is created as `dev_user`. Table, column and enum value names are in English. The *ER name* column keeps the original name from the diagram, to map it to the other team's tables later.

## Legend

| Mark | Meaning |
|---|---|
| PK | Primary key |
| FK | Foreign key |
| UQ | Unique |
| Required: Yes | `NOT NULL` |
| Required: No | Optional (nullable) |

Authorship foreign keys (`created_by`, `issued_by`, `handled_by`, `assigned_by`, `recorded_by`, `confirmed_by`, `reviewed_by`, `updated_by`) point to `user`. The diagram does not draw them.

Money is stored in cents (`*_cents`), weights in grams (`*_g`) and sizes in centimetres (`*_cm`).

The `service` user type is not in the diagram. It comes from the specification, for accounts that are not people, such as the simulator.

## Tables

| Table | Created as | ER name | Area |
|---|---|---|---|
| [`department`](#department) | `dev_department` | `departamento` | Users, roles, permissions and audit |
| [`user`](#user) | `dev_user` | `usuario` | Users, roles, permissions and audit |
| [`role`](#role) | `dev_role` | `rol` | Users, roles, permissions and audit |
| [`permission`](#permission) | `dev_permission` | `permiso` | Users, roles, permissions and audit |
| [`role_permission`](#role_permission) | `dev_role_permission` | `rol_permiso` | Users, roles, permissions and audit |
| [`user_role`](#user_role) | `dev_user_role` | `usuario_rol` | Users, roles, permissions and audit |
| [`audit_log`](#audit_log) | `dev_audit_log` | `auditoria` | Users, roles, permissions and audit |
| [`setting`](#setting) | `dev_setting` | `configuracion` | Users, roles, permissions and audit |
| [`event`](#event) | `dev_event` | — | Users, roles, permissions and audit |
| [`customer`](#customer) | `dev_customer` | `cliente` | Customers, suppliers and items |
| [`supplier`](#supplier) | `dev_supplier` | `proveedor` | Customers, suppliers and items |
| [`item`](#item) | `dev_item` | `articulo` | Customers, suppliers and items |
| [`trusted_contact`](#trusted_contact) | `dev_trusted_contact` | `contacto_confianza` | Communication (corporate mail) |
| [`message`](#message) | `dev_message` | `mensaje` | Communication (corporate mail) |
| [`message_recipient`](#message_recipient) | `dev_message_recipient` | `mensaje_destinatario` | Communication (corporate mail) |
| [`message_attachment`](#message_attachment) | `dev_message_attachment` | `mensaje_adjunto` | Communication (corporate mail) |
| [`order`](#order) | `dev_order` | `pedido` | Orders, delivery notes and invoices |
| [`order_line`](#order_line) | `dev_order_line` | `pedido_linea` | Orders, delivery notes and invoices |
| [`delivery_note`](#delivery_note) | `dev_delivery_note` | `albaran` | Orders, delivery notes and invoices |
| [`invoice`](#invoice) | `dev_invoice` | `factura` | Orders, delivery notes and invoices |
| [`rate`](#rate) | `dev_rate` | `tarifa` | Logistics: rates, pickup points and shipments |
| [`pickup_point`](#pickup_point) | `dev_pickup_point` | `punto_recogida` | Logistics: rates, pickup points and shipments |
| [`shipment`](#shipment) | `dev_shipment` | `envio` | Logistics: rates, pickup points and shipments |
| [`shipment_status`](#shipment_status) | `dev_shipment_status` | `estado_envio` | Logistics: rates, pickup points and shipments |
| [`payment`](#payment) | `dev_payment` | `pago` | Logistics: rates, pickup points and shipments |
| [`commission`](#commission) | `dev_commission` | `comision` | Logistics: rates, pickup points and shipments |
| [`vehicle`](#vehicle) | `dev_vehicle` | `vehiculo` | Fleet: vehicles, drivers, maintenance and breakdowns |
| [`driver`](#driver) | `dev_driver` | `repartidor` | Fleet: vehicles, drivers, maintenance and breakdowns |
| [`vehicle_assignment`](#vehicle_assignment) | `dev_vehicle_assignment` | `asignacion_vehiculo` | Fleet: vehicles, drivers, maintenance and breakdowns |
| [`vehicle_incident`](#vehicle_incident) | `dev_vehicle_incident` | `incidencia_vehiculo` | Fleet: vehicles, drivers, maintenance and breakdowns |
| [`vehicle_maintenance`](#vehicle_maintenance) | `dev_vehicle_maintenance` | `mantenimiento_vehiculo` | Fleet: vehicles, drivers, maintenance and breakdowns |
| [`route`](#route) | `dev_route` | `ruta` | Routes, tracking and delivery |
| [`stop`](#stop) | `dev_stop` | `parada` | Routes, tracking and delivery |
| [`position`](#position) | `dev_position` | `posicion` | Routes, tracking and delivery |
| [`delivery`](#delivery) | `dev_delivery` | `entrega` | Routes, tracking and delivery |
| [`folder`](#folder) | `dev_folder` | `carpeta` | Document management and claims |
| [`folder_permission`](#folder_permission) | `dev_folder_permission` | `carpeta_permiso` | Document management and claims |
| [`document`](#document) | `dev_document` | `documento` | Document management and claims |
| [`claim`](#claim) | `dev_claim` | `reclamacion` | Document management and claims |
| [`alert`](#alert) | `dev_alert` | `alerta` | Alerts |

## 1. Users, roles, permissions and audit

### `department`

ER name: `departamento`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `name` | `VARCHAR(50)` | Yes | `nombre` |
|  | `description` | `VARCHAR(255)` | No | `descripcion` |

### `user`

ER name: `usuario`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `email` | `VARCHAR(150)` | Yes | `email` |
|  | `password_hash` | `VARCHAR(255)` | Yes | `hash_contrasena` |
|  | `name` | `VARCHAR(80)` | Yes | `nombre` |
|  | `surname` | `VARCHAR(120)` | No | `apellidos` |
|  | `phone` | `VARCHAR(20)` | No | `telefono` |
|  | `type` | `ENUM(admin, employee, collaborator, customer, service)` | Yes | `tipo` |
| FK | `department_id` | `INT` | No | `departamento_id` |
|  | `is_department_head` | `TINYINT(1)` | Yes | `es_jefe_departamento` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
|  | `failed_attempts` | `TINYINT` | Yes | `intentos_fallidos` |
|  | `locked_until` | `DATETIME` | No | `bloqueado_hasta` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `role`

ER name: `rol`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
|  | `name` | `VARCHAR(60)` | Yes | `nombre` |
| FK | `department_id` | `INT` | No | `departamento_id` |
|  | `description` | `VARCHAR(255)` | No | `descripcion` |
| FK | `created_by` | `INT` | Yes | `creado_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `permission`

ER name: `permiso`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `code` | `VARCHAR(80)` | Yes | `codigo` |
|  | `description` | `VARCHAR(255)` | No | `descripcion` |
| FK | `department_id` | `INT` | No | `departamento_id` |

### `role_permission`

ER name: `rol_permiso`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK FK | `role_id` | `INT` | Yes | `rol_id` |
| PK FK | `permission_id` | `INT` | Yes | `permiso_id` |

### `user_role`

ER name: `usuario_rol`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK FK | `user_id` | `INT` | Yes | `usuario_id` |
| PK FK | `role_id` | `INT` | Yes | `rol_id` |
| FK | `assigned_by` | `INT` | Yes | `asignado_por` |
|  | `assigned_at` | `DATETIME` | Yes | `asignado_en` |

### `audit_log`

ER name: `auditoria`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
| FK | `user_id` | `INT` | No | `usuario_id` |
|  | `action` | `ENUM(create, update, delete, read, login, login_failed, download)` | Yes | `accion` |
|  | `entity` | `VARCHAR(50)` | Yes | `entidad` |
|  | `entity_id` | `BIGINT` | No | `entidad_id` |
|  | `ip` | `VARCHAR(45)` | No | `ip` |
|  | `data_before` | `JSON` | No | `datos_antes` |
|  | `data_after` | `JSON` | No | `datos_despues` |
|  | `date` | `DATETIME(3)` | Yes | `fecha` |

### `setting`

ER name: `configuracion`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `name` | `VARCHAR(80)` | Yes | `clave` |
|  | `value` | `VARCHAR(500)` | Yes | `valor` |
|  | `description` | `VARCHAR(255)` | No | `descripcion` |
| FK | `updated_by` | `INT` | No | `modificado_por` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `event`

Not in the ER diagram: it comes from [ADR 0005](adr/0005-domain-event-bus.md). The event recorder appends every domain event; rows are never updated or deleted. An index on (`type`, `occurred_at`) serves the daily summary.

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | — |
|  | `type` | `VARCHAR(64)` | Yes | — |
|  | `data` | `JSON` | Yes | — |
|  | `actor` | `VARCHAR(150)` | No | — |
|  | `occurred_at` | `DATETIME(3)` | Yes | — |

## 2. Customers, suppliers and items

### `customer`

ER name: `cliente`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
|  | `type` | `ENUM(individual, business)` | Yes | `tipo` |
| UQ | `tax_id` | `VARCHAR(15)` | Yes | `nif` |
|  | `name` | `VARCHAR(150)` | Yes | `nombre` |
|  | `email` | `VARCHAR(150)` | No | `email` |
|  | `phone` | `VARCHAR(20)` | No | `telefono` |
|  | `address` | `VARCHAR(200)` | No | `direccion` |
|  | `postal_code` | `CHAR(5)` | No | `codigo_postal` |
|  | `city` | `VARCHAR(80)` | No | `ciudad` |
|  | `province` | `VARCHAR(80)` | No | `provincia` |
|  | `latitude` | `DECIMAL(9,6)` | No | `latitud` |
|  | `longitude` | `DECIMAL(9,6)` | No | `longitud` |
|  | `billing_mode` | `ENUM(immediate, fixed_date)` | Yes | `modo_cobro` |
|  | `billing_day` | `TINYINT` | No | `dia_cobro` |
|  | `max_instalments` | `TINYINT` | Yes | `plazos_max` |
| FK UQ | `user_id` | `INT` | No | `usuario_id` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `supplier`

ER name: `proveedor`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `tax_id` | `VARCHAR(15)` | Yes | `nif` |
|  | `name` | `VARCHAR(150)` | Yes | `nombre` |
|  | `email` | `VARCHAR(150)` | No | `email` |
|  | `phone` | `VARCHAR(20)` | No | `telefono` |
|  | `address` | `VARCHAR(200)` | No | `direccion` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `item`

ER name: `articulo`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `supplier_id` | `INT` | No | `proveedor_id` |
| UQ | `reference` | `VARCHAR(40)` | Yes | `referencia` |
|  | `name` | `VARCHAR(150)` | Yes | `nombre` |
|  | `description` | `TEXT` | No | `descripcion` |
|  | `own` | `TINYINT(1)` | Yes | `propio` |
|  | `price_cents` | `INT` | No | `precio_centimos` |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes | `tipo_iva` |
|  | `weight_g` | `INT` | No | `peso_g` |
|  | `stock` | `INT` | No | `stock` |
|  | `min_stock` | `INT` | No | `stock_minimo` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

## 3. Communication (corporate mail)

### `trusted_contact`

ER name: `contacto_confianza`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `email` | `VARCHAR(150)` | Yes | `email` |
|  | `name` | `VARCHAR(150)` | Yes | `nombre` |
| FK | `customer_id` | `INT` | No | `cliente_id` |
| FK | `supplier_id` | `INT` | No | `proveedor_id` |
|  | `status` | `ENUM(requested, approved, rejected)` | Yes | `estado` |
| FK | `reviewed_by` | `INT` | No | `revisado_por` |
|  | `reviewed_at` | `DATETIME` | No | `revisado_en` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `message`

ER name: `mensaje`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
| FK | `sender_id` | `INT` | No | `remitente_id` |
| FK | `sender_contact_id` | `INT` | No | `remitente_contacto_id` |
| FK | `reply_to_id` | `BIGINT` | No | `respuesta_a_id` |
|  | `type` | `ENUM(internal, external)` | Yes | `tipo` |
|  | `subject` | `VARCHAR(200)` | Yes | `asunto` |
|  | `body` | `MEDIUMTEXT` | Yes | `cuerpo` |
|  | `status` | `ENUM(draft, sent, error)` | Yes | `estado` |
|  | `sent_at` | `DATETIME` | No | `enviado_en` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `message_recipient`

ER name: `mensaje_destinatario`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
| FK | `message_id` | `BIGINT` | Yes | `mensaje_id` |
| FK | `user_id` | `INT` | No | `usuario_id` |
| FK | `contact_id` | `INT` | No | `contacto_id` |
|  | `type` | `ENUM(to, cc)` | Yes | `tipo` |
|  | `read_at` | `DATETIME` | No | `leido_en` |
|  | `archived` | `TINYINT(1)` | Yes | `archivado` |

### `message_attachment`

ER name: `mensaje_adjunto`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
| FK | `message_id` | `BIGINT` | Yes | `mensaje_id` |
|  | `name` | `VARCHAR(255)` | Yes | `nombre` |
|  | `file_path` | `VARCHAR(255)` | Yes | `ruta_fichero` |
|  | `mime_type` | `VARCHAR(100)` | Yes | `tipo_mime` |
|  | `size_bytes` | `BIGINT` | Yes | `tamano_bytes` |

## 4. Orders, delivery notes and invoices

### `order`

ER name: `pedido`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `number` | `VARCHAR(20)` | Yes | `numero` |
| FK | `customer_id` | `INT` | Yes | `cliente_id` |
|  | `date` | `DATE` | Yes | `fecha` |
|  | `channel` | `ENUM(phone, email, web)` | Yes | `canal` |
|  | `net_cents` | `INT` | Yes | `base_centimos` |
|  | `tax_cents` | `INT` | Yes | `impuestos_centimos` |
|  | `total_cents` | `INT` | Yes | `total_centimos` |
|  | `status` | `ENUM(registered, in_logistics, delivered, cancelled, returned)` | Yes | `estado` |
| FK | `handled_by` | `INT` | Yes | `gestionado_por` |
|  | `notes` | `VARCHAR(500)` | No | `observaciones` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `order_line`

ER name: `pedido_linea`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `order_id` | `INT` | Yes | `pedido_id` |
| FK | `item_id` | `INT` | Yes | `articulo_id` |
|  | `quantity` | `INT` | Yes | `cantidad` |
|  | `unit_price_cents` | `INT` | Yes | `precio_unitario_centimos` |
|  | `vat_rate` | `DECIMAL(5,2)` | Yes | `tipo_iva` |

### `delivery_note`

ER name: `albaran`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `number` | `VARCHAR(20)` | Yes | `numero` |
| FK UQ | `order_id` | `INT` | Yes | `pedido_id` |
| FK | `invoice_id` | `INT` | No | `factura_id` |
|  | `delivery_date` | `DATE` | No | `fecha_entrega` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `invoice`

ER name: `factura`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `number` | `VARCHAR(20)` | Yes | `numero` |
| FK | `customer_id` | `INT` | Yes | `cliente_id` |
|  | `issue_date` | `DATE` | Yes | `fecha_emision` |
|  | `due_date` | `DATE` | Yes | `fecha_vencimiento` |
|  | `net_cents` | `INT` | Yes | `base_centimos` |
|  | `tax_cents` | `INT` | Yes | `impuestos_centimos` |
|  | `total_cents` | `INT` | Yes | `total_centimos` |
|  | `instalments` | `TINYINT` | Yes | `num_plazos` |
|  | `status` | `ENUM(pending, paid, overdue, cancelled)` | Yes | `estado` |
| FK | `issued_by` | `INT` | Yes | `emitida_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

## 5. Logistics: rates, pickup points and shipments

### `rate`

ER name: `tarifa`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
|  | `type` | `ENUM(letter, parcel)` | Yes | `tipo` |
|  | `name` | `VARCHAR(80)` | Yes | `nombre` |
|  | `max_weight_g` | `INT` | Yes | `peso_max_g` |
|  | `max_length_cm` | `SMALLINT` | No | `largo_max_cm` |
|  | `max_width_cm` | `SMALLINT` | No | `ancho_max_cm` |
|  | `max_height_cm` | `SMALLINT` | No | `alto_max_cm` |
|  | `price_cents` | `INT` | Yes | `precio_centimos` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `pickup_point`

ER name: `punto_recogida`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
|  | `name` | `VARCHAR(150)` | Yes | `nombre` |
|  | `type` | `ENUM(own, external)` | Yes | `tipo` |
|  | `tax_id` | `VARCHAR(15)` | No | `nif` |
|  | `phone` | `VARCHAR(20)` | No | `telefono` |
|  | `email` | `VARCHAR(150)` | No | `email` |
|  | `address` | `VARCHAR(200)` | Yes | `direccion` |
|  | `postal_code` | `CHAR(5)` | Yes | `codigo_postal` |
|  | `city` | `VARCHAR(80)` | Yes | `ciudad` |
|  | `latitude` | `DECIMAL(9,6)` | Yes | `latitud` |
|  | `longitude` | `DECIMAL(9,6)` | Yes | `longitud` |
|  | `opening_hours` | `VARCHAR(200)` | No | `horario` |
|  | `commission_pct` | `DECIMAL(5,2)` | Yes | `comision_pct` |
| FK UQ | `user_id` | `INT` | No | `usuario_id` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
| FK | `created_by` | `INT` | Yes | `creado_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `shipment`

ER name: `envio`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `tracking_code` | `VARCHAR(20)` | Yes | `codigo_seguimiento` |
| UQ | `qr_code` | `VARCHAR(64)` | Yes | `codigo_qr` |
| FK | `business_customer_id` | `INT` | Yes | `empresa_cliente_id` |
| FK | `order_id` | `INT` | No | `pedido_id` |
| FK | `original_shipment_id` | `INT` | No | `envio_original_id` |
|  | `is_return` | `TINYINT(1)` | Yes | `es_devolucion` |
| FK | `rate_id` | `INT` | Yes | `tarifa_id` |
|  | `sender_name` | `VARCHAR(150)` | Yes | `remitente_nombre` |
|  | `sender_address` | `VARCHAR(200)` | Yes | `remitente_direccion` |
|  | `recipient_name` | `VARCHAR(150)` | Yes | `destinatario_nombre` |
|  | `recipient_email` | `VARCHAR(150)` | No | `destinatario_email` |
|  | `recipient_phone` | `VARCHAR(20)` | No | `destinatario_telefono` |
|  | `recipient_address` | `VARCHAR(200)` | Yes | `destinatario_direccion` |
|  | `recipient_postal_code` | `CHAR(5)` | Yes | `destinatario_cp` |
|  | `recipient_city` | `VARCHAR(80)` | Yes | `destinatario_ciudad` |
|  | `destination_latitude` | `DECIMAL(9,6)` | No | `destino_latitud` |
|  | `destination_longitude` | `DECIMAL(9,6)` | No | `destino_longitud` |
| FK | `pickup_point_id` | `INT` | No | `punto_recogida_id` |
|  | `weight_g` | `INT` | Yes | `peso_g` |
|  | `length_cm` | `SMALLINT` | No | `largo_cm` |
|  | `width_cm` | `SMALLINT` | No | `ancho_cm` |
|  | `height_cm` | `SMALLINT` | No | `alto_cm` |
|  | `amount_cents` | `INT` | Yes | `importe_centimos` |
|  | `declared_value_cents` | `INT` | No | `valor_declarado_centimos` |
|  | `pin_hash` | `VARCHAR(255)` | No | `pin_hash` |
|  | `status` | `ENUM(registered, paid, in_warehouse, assigned, out_for_delivery, at_pickup_point, delivered, cancelled, incident)` | Yes | `estado` |
|  | `estimated_at` | `DATETIME` | No | `hora_estimada` |
| FK | `created_by` | `INT` | No | `creado_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `shipment_status`

ER name: `estado_envio`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
| FK | `shipment_id` | `INT` | Yes | `envio_id` |
|  | `status` | `ENUM(registered, paid, in_warehouse, assigned, out_for_delivery, at_pickup_point, delivered, cancelled, incident)` | Yes | `estado` |
| FK | `user_id` | `INT` | No | `usuario_id` |
|  | `latitude` | `DECIMAL(9,6)` | No | `latitud` |
|  | `longitude` | `DECIMAL(9,6)` | No | `longitud` |
|  | `comment` | `VARCHAR(255)` | No | `comentario` |
|  | `date` | `DATETIME` | Yes | `fecha` |

### `payment`

ER name: `pago`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `invoice_id` | `INT` | No | `factura_id` |
| FK | `shipment_id` | `INT` | No | `envio_id` |
|  | `amount_cents` | `INT` | Yes | `importe_centimos` |
|  | `method` | `ENUM(cash, card, redsys, bank_transfer)` | Yes | `metodo` |
|  | `instalment_number` | `TINYINT` | Yes | `num_plazo` |
|  | `status` | `ENUM(pending, collected, failed, refunded)` | Yes | `estado` |
| UQ | `redsys_reference` | `VARCHAR(40)` | No | `referencia_redsys` |
|  | `due_date` | `DATE` | No | `fecha_prevista` |
|  | `paid_at` | `DATETIME` | No | `fecha_cobro` |
| FK | `recorded_by` | `INT` | No | `registrado_por` |

### `commission`

ER name: `comision`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `pickup_point_id` | `INT` | Yes | `punto_recogida_id` |
| FK | `shipment_id` | `INT` | Yes | `envio_id` |
|  | `amount_cents` | `INT` | Yes | `importe_centimos` |
|  | `settled` | `TINYINT(1)` | Yes | `liquidada` |
|  | `date` | `DATE` | Yes | `fecha` |

## 6. Fleet: vehicles, drivers, maintenance and breakdowns

### `vehicle`

ER name: `vehiculo`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| UQ | `plate` | `VARCHAR(10)` | Yes | `matricula` |
|  | `type` | `ENUM(motorbike, van, truck)` | Yes | `tipo` |
|  | `make_model` | `VARCHAR(80)` | No | `marca_modelo` |
|  | `max_load_kg` | `DECIMAL(7,2)` | Yes | `carga_max_kg` |
|  | `max_volume_m3` | `DECIMAL(6,2)` | No | `volumen_max_m3` |
|  | `required_licence` | `ENUM(A, B, C)` | Yes | `permiso_requerido` |
|  | `mileage_km` | `INT` | Yes | `kilometraje` |
|  | `mot_date` | `DATE` | No | `fecha_itv` |
|  | `next_service_date` | `DATE` | No | `fecha_proxima_revision` |
|  | `status` | `ENUM(active, broken_down, in_workshop, retired)` | Yes | `estado` |
|  | `notes` | `VARCHAR(255)` | No | `notas` |

### `driver`

ER name: `repartidor`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK UQ | `user_id` | `INT` | Yes | `usuario_id` |
|  | `driving_licences` | `SET(A, B, C)` | Yes | `permisos_conducir` |
|  | `available` | `TINYINT(1)` | Yes | `disponible` |
|  | `unavailable_reason` | `VARCHAR(100)` | No | `motivo_no_disponible` |

### `vehicle_assignment`

ER name: `asignacion_vehiculo`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `vehicle_id` | `INT` | Yes | `vehiculo_id` |
| FK | `driver_id` | `INT` | Yes | `repartidor_id` |
|  | `date` | `DATE` | Yes | `fecha` |
|  | `origin` | `ENUM(automatic, manual, rescue)` | Yes | `origen` |
|  | `status` | `ENUM(proposed, confirmed, cancelled)` | Yes | `estado` |
| FK | `confirmed_by` | `INT` | No | `confirmada_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `vehicle_incident`

ER name: `incidencia_vehiculo`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `vehicle_id` | `INT` | Yes | `vehiculo_id` |
| FK | `driver_id` | `INT` | No | `repartidor_id` |
| FK | `route_id` | `INT` | No | `ruta_id` |
|  | `type` | `ENUM(breakdown, puncture, accident, out_of_fuel, other)` | Yes | `tipo` |
|  | `origin` | `ENUM(app_button, automatic_detection, manager)` | Yes | `origen` |
|  | `description` | `VARCHAR(500)` | No | `descripcion` |
|  | `latitude` | `DECIMAL(9,6)` | No | `latitud` |
|  | `longitude` | `DECIMAL(9,6)` | No | `longitud` |
|  | `status` | `ENUM(open, rescue_in_progress, resolved)` | Yes | `estado` |
| FK | `rescue_route_id` | `INT` | No | `ruta_rescate_id` |
| FK | `rescue_vehicle_id` | `INT` | No | `vehiculo_rescate_id` |
|  | `reported_at` | `DATETIME` | Yes | `notificada_en` |
|  | `resolved_at` | `DATETIME` | No | `resuelta_en` |

### `vehicle_maintenance`

ER name: `mantenimiento_vehiculo`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `vehicle_id` | `INT` | Yes | `vehiculo_id` |
|  | `type` | `ENUM(service, mot, repair)` | Yes | `tipo` |
| FK | `incident_id` | `INT` | No | `incidencia_id` |
|  | `description` | `VARCHAR(500)` | No | `descripcion` |
|  | `workshop` | `VARCHAR(150)` | No | `taller` |
|  | `start_date` | `DATE` | Yes | `fecha_inicio` |
|  | `expected_end_date` | `DATE` | No | `fecha_fin_prevista` |
|  | `end_date` | `DATE` | No | `fecha_fin` |
|  | `mileage_km` | `INT` | No | `kilometraje` |
|  | `cost_cents` | `INT` | No | `coste_centimos` |
| FK | `document_id` | `INT` | No | `documento_id` |
|  | `status` | `ENUM(scheduled, in_workshop, finished, cancelled)` | Yes | `estado` |
| FK | `recorded_by` | `INT` | Yes | `registrado_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

## 7. Routes, tracking and delivery

### `route`

ER name: `ruta`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
|  | `date` | `DATE` | Yes | `fecha` |
| FK | `vehicle_id` | `INT` | Yes | `vehiculo_id` |
| FK | `driver_id` | `INT` | Yes | `repartidor_id` |
|  | `status` | `ENUM(proposed, confirmed, in_progress, closed)` | Yes | `estado` |
|  | `deviation_threshold_m` | `INT` | Yes | `umbral_desvio_m` |
|  | `geometry` | `JSON` | No | `geometria` |
| FK | `confirmed_by` | `INT` | No | `confirmada_por` |
|  | `confirmed_at` | `DATETIME` | No | `confirmada_en` |

### `stop`

ER name: `parada`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `route_id` | `INT` | Yes | `ruta_id` |
|  | `sequence` | `SMALLINT` | Yes | `orden` |
|  | `type` | `ENUM(delivery, pickup, pickup_point)` | Yes | `tipo` |
| FK | `shipment_id` | `INT` | No | `envio_id` |
| FK | `pickup_point_id` | `INT` | No | `punto_recogida_id` |
|  | `estimated_at` | `DATETIME` | No | `hora_estimada` |
|  | `actual_at` | `DATETIME` | No | `hora_real` |
|  | `status` | `ENUM(pending, done, cancelled, failed, reassigned)` | Yes | `estado` |
| FK | `reassigned_from_route_id` | `INT` | No | `reasignada_desde_ruta_id` |

### `position`

ER name: `posicion`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
| FK | `vehicle_id` | `INT` | Yes | `vehiculo_id` |
| FK | `route_id` | `INT` | No | `ruta_id` |
|  | `latitude` | `DECIMAL(9,6)` | Yes | `latitud` |
|  | `longitude` | `DECIMAL(9,6)` | Yes | `longitud` |
|  | `speed_kmh` | `DECIMAL(5,1)` | No | `velocidad_kmh` |
|  | `simulated` | `TINYINT(1)` | Yes | `simulada` |
|  | `recorded_at` | `DATETIME(3)` | Yes | `registrada_en` |

### `delivery`

ER name: `entrega`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK UQ | `shipment_id` | `INT` | Yes | `envio_id` |
| FK | `driver_id` | `INT` | No | `repartidor_id` |
| FK | `pickup_point_id` | `INT` | No | `punto_recogida_id` |
|  | `receiver_name` | `VARCHAR(150)` | Yes | `receptor_nombre` |
|  | `receiver_id_number` | `VARCHAR(9)` | Yes | `receptor_dni` |
|  | `id_number_valid` | `TINYINT(1)` | Yes | `dni_valido` |
|  | `signature_path` | `VARCHAR(255)` | Yes | `firma_ruta` |
|  | `pin_verified` | `TINYINT(1)` | No | `pin_verificado` |
|  | `latitude` | `DECIMAL(9,6)` | No | `latitud` |
|  | `longitude` | `DECIMAL(9,6)` | No | `longitud` |
|  | `delivered_at` | `DATETIME` | Yes | `entregado_en` |

## 8. Document management and claims

### `folder`

ER name: `carpeta`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
|  | `name` | `VARCHAR(150)` | Yes | `nombre` |
| FK | `parent_folder_id` | `INT` | No | `carpeta_padre_id` |
| FK | `department_id` | `INT` | No | `departamento_id` |
| FK | `customer_id` | `INT` | No | `cliente_id` |
| FK | `owner_id` | `INT` | Yes | `propietario_id` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |

### `folder_permission`

ER name: `carpeta_permiso`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK FK | `folder_id` | `INT` | Yes | `carpeta_id` |
| PK FK | `role_id` | `INT` | Yes | `rol_id` |
|  | `level` | `ENUM(view, edit)` | Yes | `nivel` |

### `document`

ER name: `documento`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `folder_id` | `INT` | Yes | `carpeta_id` |
|  | `name` | `VARCHAR(255)` | Yes | `nombre` |
|  | `file_path` | `VARCHAR(255)` | Yes | `ruta_fichero` |
|  | `mime_type` | `VARCHAR(100)` | Yes | `tipo_mime` |
|  | `size_bytes` | `BIGINT` | Yes | `tamano_bytes` |
| FK | `owner_id` | `INT` | Yes | `propietario_id` |
| FK | `order_id` | `INT` | No | `pedido_id` |
| FK | `shipment_id` | `INT` | No | `envio_id` |
|  | `active` | `TINYINT(1)` | Yes | `activo` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `updated_at` | `DATETIME` | Yes | `modificado_en` |

### `claim`

ER name: `reclamacion`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `INT` | Yes | `id` |
| FK | `customer_id` | `INT` | Yes | `cliente_id` |
| FK | `shipment_id` | `INT` | No | `envio_id` |
| FK | `order_id` | `INT` | No | `pedido_id` |
|  | `channel` | `ENUM(phone, email)` | Yes | `canal` |
|  | `description` | `TEXT` | Yes | `descripcion` |
|  | `status` | `ENUM(open, in_progress, resolved, rejected)` | Yes | `estado` |
| FK | `document_id` | `INT` | No | `documento_id` |
| FK | `handled_by` | `INT` | Yes | `atendida_por` |
|  | `created_at` | `DATETIME` | Yes | `creado_en` |
|  | `closed_at` | `DATETIME` | No | `cerrada_en` |

## 9. Alerts

### `alert`

ER name: `alerta`

| Key | Column | Type | Required | ER name |
|---|---|---|---|---|
| PK | `id` | `BIGINT` | Yes | `id` |
|  | `type` | `ENUM(low_stock, unpaid, pending_invoice, route_deviation, invalid_id_number, delivery_cancelled, pending_return, data_changed, vehicle_breakdown, vehicle_stopped, vehicle_service)` | Yes | `tipo` |
|  | `entity` | `VARCHAR(50)` | Yes | `entidad` |
|  | `entity_id` | `BIGINT` | Yes | `entidad_id` |
|  | `message` | `VARCHAR(255)` | Yes | `mensaje` |
| FK | `department_id` | `INT` | No | `departamento_id` |
| FK | `user_id` | `INT` | No | `usuario_id` |
|  | `is_read` | `TINYINT(1)` | Yes | `leida` |
|  | `created_at` | `DATETIME` | Yes | `creada_en` |
