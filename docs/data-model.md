# Provisional data model (ER)

This is the team's entity-relationship model for amasOn, transcribed from the ER diagram (`amason_modelo_ER.pdf`).

> **Provisional.** The final database is MariaDB and its tables come from the other team. Until they arrive, we use these tables with a `dev` prefix to tell them apart. The exact prefix format, how the tables are created and whether table, column and value names are translated are still open questions. Until they are answered, names stay exactly as in the diagram (in Spanish).

## Legend

| Mark | Meaning |
|---|---|
| PK | Primary key |
| FK | Foreign key |
| UQ | Unique |
| Required: Yes | `NOT NULL` |
| Required: No | Optional (nullable) |

Authorship foreign keys (`creado_por`, `emitida_por`, `gestionado_por`, `asignado_por`, `registrado_por`, `confirmada_por`, `revisado_por`, `modificado_por`, `atendida_por`) point to `usuario`. The diagram does not draw them.

Money is stored in cents (`*_centimos`), weights in grams (`*_g`) and sizes in centimetres (`*_cm`).

## Areas

- [1. Users, roles, permissions and audit](#1-users-roles-permissions-and-audit): `departamento`, `usuario`, `rol`, `permiso`, `rol_permiso`, `usuario_rol`, `auditoria`, `configuracion`
- [2. Customers, suppliers and items](#2-customers-suppliers-and-items): `cliente`, `proveedor`, `articulo`
- [3. Communication (corporate mail)](#3-communication-corporate-mail): `contacto_confianza`, `mensaje`, `mensaje_destinatario`, `mensaje_adjunto`
- [4. Orders, delivery notes and invoices](#4-orders-delivery-notes-and-invoices): `pedido`, `pedido_linea`, `albaran`, `factura`
- [5. Logistics: rates, pickup points and shipments](#5-logistics-rates-pickup-points-and-shipments): `tarifa`, `punto_recogida`, `envio`, `estado_envio`, `pago`, `comision`
- [6. Fleet: vehicles, drivers, maintenance and breakdowns](#6-fleet-vehicles-drivers-maintenance-and-breakdowns): `vehiculo`, `repartidor`, `asignacion_vehiculo`, `incidencia_vehiculo`, `mantenimiento_vehiculo`
- [7. Routes, tracking and delivery](#7-routes-tracking-and-delivery): `ruta`, `parada`, `posicion`, `entrega`
- [8. Document management and claims](#8-document-management-and-claims): `carpeta`, `carpeta_permiso`, `documento`, `reclamacion`
- [9. Alerts](#9-alerts): `alerta`

## 1. Users, roles, permissions and audit

### `departamento`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `nombre` | `VARCHAR(50)` | Yes |
|  | `descripcion` | `VARCHAR(255)` | No |

### `usuario`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `email` | `VARCHAR(150)` | Yes |
|  | `hash_contrasena` | `VARCHAR(255)` | Yes |
|  | `nombre` | `VARCHAR(80)` | Yes |
|  | `apellidos` | `VARCHAR(120)` | No |
|  | `telefono` | `VARCHAR(20)` | No |
|  | `tipo` | `ENUM(admin, empleado, colaborador, cliente)` | Yes |
| FK | `departamento_id` | `INT` | No |
|  | `es_jefe_departamento` | `TINYINT(1)` | Yes |
|  | `activo` | `TINYINT(1)` | Yes |
|  | `intentos_fallidos` | `TINYINT` | Yes |
|  | `bloqueado_hasta` | `DATETIME` | No |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `rol`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
|  | `nombre` | `VARCHAR(60)` | Yes |
| FK | `departamento_id` | `INT` | No |
|  | `descripcion` | `VARCHAR(255)` | No |
| FK | `creado_por` | `INT` | Yes |
|  | `creado_en` | `DATETIME` | Yes |

### `permiso`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `codigo` | `VARCHAR(80)` | Yes |
|  | `descripcion` | `VARCHAR(255)` | No |
| FK | `departamento_id` | `INT` | No |

### `rol_permiso`

| Key | Column | Type | Required |
|---|---|---|---|
| PK FK | `rol_id` | `INT` | Yes |
| PK FK | `permiso_id` | `INT` | Yes |

### `usuario_rol`

| Key | Column | Type | Required |
|---|---|---|---|
| PK FK | `usuario_id` | `INT` | Yes |
| PK FK | `rol_id` | `INT` | Yes |
| FK | `asignado_por` | `INT` | Yes |
|  | `asignado_en` | `DATETIME` | Yes |

### `auditoria`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
| FK | `usuario_id` | `INT` | No |
|  | `accion` | `ENUM(crear, modificar, eliminar, consultar, login, login_fallido, descargar)` | Yes |
|  | `entidad` | `VARCHAR(50)` | Yes |
|  | `entidad_id` | `BIGINT` | No |
|  | `ip` | `VARCHAR(45)` | No |
|  | `datos_antes` | `JSON` | No |
|  | `datos_despues` | `JSON` | No |
|  | `fecha` | `DATETIME(3)` | Yes |

### `configuracion`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `clave` | `VARCHAR(80)` | Yes |
|  | `valor` | `VARCHAR(500)` | Yes |
|  | `descripcion` | `VARCHAR(255)` | No |
| FK | `modificado_por` | `INT` | No |
|  | `modificado_en` | `DATETIME` | Yes |

## 2. Customers, suppliers and items

### `cliente`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
|  | `tipo` | `ENUM(particular, empresa)` | Yes |
| UQ | `nif` | `VARCHAR(15)` | Yes |
|  | `nombre` | `VARCHAR(150)` | Yes |
|  | `email` | `VARCHAR(150)` | No |
|  | `telefono` | `VARCHAR(20)` | No |
|  | `direccion` | `VARCHAR(200)` | No |
|  | `codigo_postal` | `CHAR(5)` | No |
|  | `ciudad` | `VARCHAR(80)` | No |
|  | `provincia` | `VARCHAR(80)` | No |
|  | `latitud` | `DECIMAL(9,6)` | No |
|  | `longitud` | `DECIMAL(9,6)` | No |
|  | `modo_cobro` | `ENUM(inmediato, fecha_fija)` | Yes |
|  | `dia_cobro` | `TINYINT` | No |
|  | `plazos_max` | `TINYINT` | Yes |
| FK UQ | `usuario_id` | `INT` | No |
|  | `activo` | `TINYINT(1)` | Yes |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `proveedor`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `nif` | `VARCHAR(15)` | Yes |
|  | `nombre` | `VARCHAR(150)` | Yes |
|  | `email` | `VARCHAR(150)` | No |
|  | `telefono` | `VARCHAR(20)` | No |
|  | `direccion` | `VARCHAR(200)` | No |
|  | `activo` | `TINYINT(1)` | Yes |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `articulo`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `proveedor_id` | `INT` | No |
| UQ | `referencia` | `VARCHAR(40)` | Yes |
|  | `nombre` | `VARCHAR(150)` | Yes |
|  | `descripcion` | `TEXT` | No |
|  | `propio` | `TINYINT(1)` | Yes |
|  | `precio_centimos` | `INT` | No |
|  | `tipo_iva` | `DECIMAL(5,2)` | Yes |
|  | `peso_g` | `INT` | No |
|  | `stock` | `INT` | No |
|  | `stock_minimo` | `INT` | No |
|  | `activo` | `TINYINT(1)` | Yes |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

## 3. Communication (corporate mail)

### `contacto_confianza`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `email` | `VARCHAR(150)` | Yes |
|  | `nombre` | `VARCHAR(150)` | Yes |
| FK | `cliente_id` | `INT` | No |
| FK | `proveedor_id` | `INT` | No |
|  | `estado` | `ENUM(solicitado, aprobado, rechazado)` | Yes |
| FK | `revisado_por` | `INT` | No |
|  | `revisado_en` | `DATETIME` | No |
|  | `creado_en` | `DATETIME` | Yes |

### `mensaje`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
| FK | `remitente_id` | `INT` | No |
| FK | `remitente_contacto_id` | `INT` | No |
| FK | `respuesta_a_id` | `BIGINT` | No |
|  | `tipo` | `ENUM(interno, externo)` | Yes |
|  | `asunto` | `VARCHAR(200)` | Yes |
|  | `cuerpo` | `MEDIUMTEXT` | Yes |
|  | `estado` | `ENUM(borrador, enviado, error)` | Yes |
|  | `enviado_en` | `DATETIME` | No |
|  | `creado_en` | `DATETIME` | Yes |

### `mensaje_destinatario`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
| FK | `mensaje_id` | `BIGINT` | Yes |
| FK | `usuario_id` | `INT` | No |
| FK | `contacto_id` | `INT` | No |
|  | `tipo` | `ENUM(para, cc)` | Yes |
|  | `leido_en` | `DATETIME` | No |
|  | `archivado` | `TINYINT(1)` | Yes |

### `mensaje_adjunto`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
| FK | `mensaje_id` | `BIGINT` | Yes |
|  | `nombre` | `VARCHAR(255)` | Yes |
|  | `ruta_fichero` | `VARCHAR(255)` | Yes |
|  | `tipo_mime` | `VARCHAR(100)` | Yes |
|  | `tamano_bytes` | `BIGINT` | Yes |

## 4. Orders, delivery notes and invoices

### `pedido`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `numero` | `VARCHAR(20)` | Yes |
| FK | `cliente_id` | `INT` | Yes |
|  | `fecha` | `DATE` | Yes |
|  | `canal` | `ENUM(telefono, correo, web)` | Yes |
|  | `base_centimos` | `INT` | Yes |
|  | `impuestos_centimos` | `INT` | Yes |
|  | `total_centimos` | `INT` | Yes |
|  | `estado` | `ENUM(registrado, en_logistica, entregado, cancelado, devuelto)` | Yes |
| FK | `gestionado_por` | `INT` | Yes |
|  | `observaciones` | `VARCHAR(500)` | No |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `pedido_linea`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `pedido_id` | `INT` | Yes |
| FK | `articulo_id` | `INT` | Yes |
|  | `cantidad` | `INT` | Yes |
|  | `precio_unitario_centimos` | `INT` | Yes |
|  | `tipo_iva` | `DECIMAL(5,2)` | Yes |

### `albaran`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `numero` | `VARCHAR(20)` | Yes |
| FK UQ | `pedido_id` | `INT` | Yes |
| FK | `factura_id` | `INT` | No |
|  | `fecha_entrega` | `DATE` | No |
|  | `creado_en` | `DATETIME` | Yes |

### `factura`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `numero` | `VARCHAR(20)` | Yes |
| FK | `cliente_id` | `INT` | Yes |
|  | `fecha_emision` | `DATE` | Yes |
|  | `fecha_vencimiento` | `DATE` | Yes |
|  | `base_centimos` | `INT` | Yes |
|  | `impuestos_centimos` | `INT` | Yes |
|  | `total_centimos` | `INT` | Yes |
|  | `num_plazos` | `TINYINT` | Yes |
|  | `estado` | `ENUM(pendiente, pagada, vencida, anulada)` | Yes |
| FK | `emitida_por` | `INT` | Yes |
|  | `creado_en` | `DATETIME` | Yes |

## 5. Logistics: rates, pickup points and shipments

### `tarifa`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
|  | `tipo` | `ENUM(carta, paquete)` | Yes |
|  | `nombre` | `VARCHAR(80)` | Yes |
|  | `peso_max_g` | `INT` | Yes |
|  | `largo_max_cm` | `SMALLINT` | No |
|  | `ancho_max_cm` | `SMALLINT` | No |
|  | `alto_max_cm` | `SMALLINT` | No |
|  | `precio_centimos` | `INT` | Yes |
|  | `activo` | `TINYINT(1)` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `punto_recogida`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
|  | `nombre` | `VARCHAR(150)` | Yes |
|  | `tipo` | `ENUM(propio, externo)` | Yes |
|  | `nif` | `VARCHAR(15)` | No |
|  | `telefono` | `VARCHAR(20)` | No |
|  | `email` | `VARCHAR(150)` | No |
|  | `direccion` | `VARCHAR(200)` | Yes |
|  | `codigo_postal` | `CHAR(5)` | Yes |
|  | `ciudad` | `VARCHAR(80)` | Yes |
|  | `latitud` | `DECIMAL(9,6)` | Yes |
|  | `longitud` | `DECIMAL(9,6)` | Yes |
|  | `horario` | `VARCHAR(200)` | No |
|  | `comision_pct` | `DECIMAL(5,2)` | Yes |
| FK UQ | `usuario_id` | `INT` | No |
|  | `activo` | `TINYINT(1)` | Yes |
| FK | `creado_por` | `INT` | Yes |
|  | `creado_en` | `DATETIME` | Yes |

### `envio`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `codigo_seguimiento` | `VARCHAR(20)` | Yes |
| UQ | `codigo_qr` | `VARCHAR(64)` | Yes |
| FK | `empresa_cliente_id` | `INT` | Yes |
| FK | `pedido_id` | `INT` | No |
| FK | `envio_original_id` | `INT` | No |
|  | `es_devolucion` | `TINYINT(1)` | Yes |
| FK | `tarifa_id` | `INT` | Yes |
|  | `remitente_nombre` | `VARCHAR(150)` | Yes |
|  | `remitente_direccion` | `VARCHAR(200)` | Yes |
|  | `destinatario_nombre` | `VARCHAR(150)` | Yes |
|  | `destinatario_email` | `VARCHAR(150)` | No |
|  | `destinatario_telefono` | `VARCHAR(20)` | No |
|  | `destinatario_direccion` | `VARCHAR(200)` | Yes |
|  | `destinatario_cp` | `CHAR(5)` | Yes |
|  | `destinatario_ciudad` | `VARCHAR(80)` | Yes |
|  | `destino_latitud` | `DECIMAL(9,6)` | No |
|  | `destino_longitud` | `DECIMAL(9,6)` | No |
| FK | `punto_recogida_id` | `INT` | No |
|  | `peso_g` | `INT` | Yes |
|  | `largo_cm` | `SMALLINT` | No |
|  | `ancho_cm` | `SMALLINT` | No |
|  | `alto_cm` | `SMALLINT` | No |
|  | `importe_centimos` | `INT` | Yes |
|  | `valor_declarado_centimos` | `INT` | No |
|  | `pin_hash` | `VARCHAR(255)` | No |
|  | `estado` | `ENUM(registrado, pagado, en_almacen, asignado, en_reparto, en_punto_recogida, entregado, cancelado, incidencia)` | Yes |
|  | `hora_estimada` | `DATETIME` | No |
| FK | `creado_por` | `INT` | No |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `estado_envio`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
| FK | `envio_id` | `INT` | Yes |
|  | `estado` | `ENUM(registrado, pagado, en_almacen, asignado, en_reparto, en_punto_recogida, entregado, cancelado, incidencia)` | Yes |
| FK | `usuario_id` | `INT` | No |
|  | `latitud` | `DECIMAL(9,6)` | No |
|  | `longitud` | `DECIMAL(9,6)` | No |
|  | `comentario` | `VARCHAR(255)` | No |
|  | `fecha` | `DATETIME` | Yes |

### `pago`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `factura_id` | `INT` | No |
| FK | `envio_id` | `INT` | No |
|  | `importe_centimos` | `INT` | Yes |
|  | `metodo` | `ENUM(efectivo, tarjeta, redsys, transferencia)` | Yes |
|  | `num_plazo` | `TINYINT` | Yes |
|  | `estado` | `ENUM(pendiente, cobrado, fallido, reembolsado)` | Yes |
| UQ | `referencia_redsys` | `VARCHAR(40)` | No |
|  | `fecha_prevista` | `DATE` | No |
|  | `fecha_cobro` | `DATETIME` | No |
| FK | `registrado_por` | `INT` | No |

### `comision`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `punto_recogida_id` | `INT` | Yes |
| FK | `envio_id` | `INT` | Yes |
|  | `importe_centimos` | `INT` | Yes |
|  | `liquidada` | `TINYINT(1)` | Yes |
|  | `fecha` | `DATE` | Yes |

## 6. Fleet: vehicles, drivers, maintenance and breakdowns

### `vehiculo`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| UQ | `matricula` | `VARCHAR(10)` | Yes |
|  | `tipo` | `ENUM(moto, furgoneta, camion)` | Yes |
|  | `marca_modelo` | `VARCHAR(80)` | No |
|  | `carga_max_kg` | `DECIMAL(7,2)` | Yes |
|  | `volumen_max_m3` | `DECIMAL(6,2)` | No |
|  | `permiso_requerido` | `ENUM(A, B, C)` | Yes |
|  | `kilometraje` | `INT` | Yes |
|  | `fecha_itv` | `DATE` | No |
|  | `fecha_proxima_revision` | `DATE` | No |
|  | `estado` | `ENUM(activo, averiado, en_taller, baja)` | Yes |
|  | `notas` | `VARCHAR(255)` | No |

### `repartidor`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK UQ | `usuario_id` | `INT` | Yes |
|  | `permisos_conducir` | `SET(A, B, C)` | Yes |
|  | `disponible` | `TINYINT(1)` | Yes |
|  | `motivo_no_disponible` | `VARCHAR(100)` | No |

### `asignacion_vehiculo`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `vehiculo_id` | `INT` | Yes |
| FK | `repartidor_id` | `INT` | Yes |
|  | `fecha` | `DATE` | Yes |
|  | `origen` | `ENUM(automatica, manual, rescate)` | Yes |
|  | `estado` | `ENUM(propuesta, confirmada, anulada)` | Yes |
| FK | `confirmada_por` | `INT` | No |
|  | `creado_en` | `DATETIME` | Yes |

### `incidencia_vehiculo`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `vehiculo_id` | `INT` | Yes |
| FK | `repartidor_id` | `INT` | No |
| FK | `ruta_id` | `INT` | No |
|  | `tipo` | `ENUM(averia, pinchazo, accidente, sin_combustible, otro)` | Yes |
|  | `origen` | `ENUM(boton_app, deteccion_automatica, encargado)` | Yes |
|  | `descripcion` | `VARCHAR(500)` | No |
|  | `latitud` | `DECIMAL(9,6)` | No |
|  | `longitud` | `DECIMAL(9,6)` | No |
|  | `estado` | `ENUM(abierta, rescate_en_curso, resuelta)` | Yes |
| FK | `ruta_rescate_id` | `INT` | No |
| FK | `vehiculo_rescate_id` | `INT` | No |
|  | `notificada_en` | `DATETIME` | Yes |
|  | `resuelta_en` | `DATETIME` | No |

### `mantenimiento_vehiculo`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `vehiculo_id` | `INT` | Yes |
|  | `tipo` | `ENUM(revision, itv, reparacion)` | Yes |
| FK | `incidencia_id` | `INT` | No |
|  | `descripcion` | `VARCHAR(500)` | No |
|  | `taller` | `VARCHAR(150)` | No |
|  | `fecha_inicio` | `DATE` | Yes |
|  | `fecha_fin_prevista` | `DATE` | No |
|  | `fecha_fin` | `DATE` | No |
|  | `kilometraje` | `INT` | No |
|  | `coste_centimos` | `INT` | No |
| FK | `documento_id` | `INT` | No |
|  | `estado` | `ENUM(programado, en_taller, finalizado, cancelado)` | Yes |
| FK | `registrado_por` | `INT` | Yes |
|  | `creado_en` | `DATETIME` | Yes |

## 7. Routes, tracking and delivery

### `ruta`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
|  | `fecha` | `DATE` | Yes |
| FK | `vehiculo_id` | `INT` | Yes |
| FK | `repartidor_id` | `INT` | Yes |
|  | `estado` | `ENUM(propuesta, confirmada, en_curso, cerrada)` | Yes |
|  | `umbral_desvio_m` | `INT` | Yes |
|  | `geometria` | `JSON` | No |
| FK | `confirmada_por` | `INT` | No |
|  | `confirmada_en` | `DATETIME` | No |

### `parada`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `ruta_id` | `INT` | Yes |
|  | `orden` | `SMALLINT` | Yes |
|  | `tipo` | `ENUM(entrega, recogida, punto_recogida)` | Yes |
| FK | `envio_id` | `INT` | No |
| FK | `punto_recogida_id` | `INT` | No |
|  | `hora_estimada` | `DATETIME` | No |
|  | `hora_real` | `DATETIME` | No |
|  | `estado` | `ENUM(pendiente, hecha, cancelada, fallida, reasignada)` | Yes |
| FK | `reasignada_desde_ruta_id` | `INT` | No |

### `posicion`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
| FK | `vehiculo_id` | `INT` | Yes |
| FK | `ruta_id` | `INT` | No |
|  | `latitud` | `DECIMAL(9,6)` | Yes |
|  | `longitud` | `DECIMAL(9,6)` | Yes |
|  | `velocidad_kmh` | `DECIMAL(5,1)` | No |
|  | `simulada` | `TINYINT(1)` | Yes |
|  | `registrada_en` | `DATETIME(3)` | Yes |

### `entrega`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK UQ | `envio_id` | `INT` | Yes |
| FK | `repartidor_id` | `INT` | No |
| FK | `punto_recogida_id` | `INT` | No |
|  | `receptor_nombre` | `VARCHAR(150)` | Yes |
|  | `receptor_dni` | `VARCHAR(9)` | Yes |
|  | `dni_valido` | `TINYINT(1)` | Yes |
|  | `firma_ruta` | `VARCHAR(255)` | Yes |
|  | `pin_verificado` | `TINYINT(1)` | No |
|  | `latitud` | `DECIMAL(9,6)` | No |
|  | `longitud` | `DECIMAL(9,6)` | No |
|  | `entregado_en` | `DATETIME` | Yes |

## 8. Document management and claims

### `carpeta`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
|  | `nombre` | `VARCHAR(150)` | Yes |
| FK | `carpeta_padre_id` | `INT` | No |
| FK | `departamento_id` | `INT` | No |
| FK | `cliente_id` | `INT` | No |
| FK | `propietario_id` | `INT` | Yes |
|  | `creado_en` | `DATETIME` | Yes |

### `carpeta_permiso`

| Key | Column | Type | Required |
|---|---|---|---|
| PK FK | `carpeta_id` | `INT` | Yes |
| PK FK | `rol_id` | `INT` | Yes |
|  | `nivel` | `ENUM(ver, editar)` | Yes |

### `documento`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `carpeta_id` | `INT` | Yes |
|  | `nombre` | `VARCHAR(255)` | Yes |
|  | `ruta_fichero` | `VARCHAR(255)` | Yes |
|  | `tipo_mime` | `VARCHAR(100)` | Yes |
|  | `tamano_bytes` | `BIGINT` | Yes |
| FK | `propietario_id` | `INT` | Yes |
| FK | `pedido_id` | `INT` | No |
| FK | `envio_id` | `INT` | No |
|  | `activo` | `TINYINT(1)` | Yes |
|  | `creado_en` | `DATETIME` | Yes |
|  | `modificado_en` | `DATETIME` | Yes |

### `reclamacion`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `INT` | Yes |
| FK | `cliente_id` | `INT` | Yes |
| FK | `envio_id` | `INT` | No |
| FK | `pedido_id` | `INT` | No |
|  | `canal` | `ENUM(telefono, correo)` | Yes |
|  | `descripcion` | `TEXT` | Yes |
|  | `estado` | `ENUM(abierta, en_curso, resuelta, rechazada)` | Yes |
| FK | `documento_id` | `INT` | No |
| FK | `atendida_por` | `INT` | Yes |
|  | `creado_en` | `DATETIME` | Yes |
|  | `cerrada_en` | `DATETIME` | No |

## 9. Alerts

### `alerta`

| Key | Column | Type | Required |
|---|---|---|---|
| PK | `id` | `BIGINT` | Yes |
|  | `tipo` | `ENUM(stock_bajo, impago, factura_pendiente, desvio_ruta, dni_invalido, cancelacion_reparto, devolucion_pendiente, dato_modificado, averia_vehiculo, vehiculo_parado, revision_vehiculo)` | Yes |
|  | `entidad` | `VARCHAR(50)` | Yes |
|  | `entidad_id` | `BIGINT` | Yes |
|  | `mensaje` | `VARCHAR(255)` | Yes |
| FK | `departamento_id` | `INT` | No |
| FK | `usuario_id` | `INT` | No |
|  | `leida` | `TINYINT(1)` | Yes |
|  | `creada_en` | `DATETIME` | Yes |
