# Technical specification – amaSón management software

Version 2 · December 11, 2026 · Tore

## Changes from the December 10 version

- **Database:** **MariaDB** on a shared server. Another team still builds the database. Login, files and real time stay in the Rust API.
- **Web apps:** **Angular** instead of React + Vite.
- **Dates:** ISO 8601 text with seconds precision and the Madrid UTC offset (for example, `2026-12-11T11:46:00+01:00`).
- **WebSocket:** the first message is `{"token": "<jwt>"}`. The simulator reads its token from the `SIMULATOR_TOKEN` variable. That token belongs to a **service account** whose role can only send positions.
- **Plan:** 3 two-day sprints with the final delivery on December 18, instead of 10 sprints.
- **Language:** the document is now in English, and so are the API and WebSocket routes (for example, `/api/v1/shipments`). Table, field and state names keep their original form, as in the December 10 version.

> **Still to decide:** who backs up the shared MariaDB server, and how often.

## Rust feasibility

Rust is a good fit for the backend and the van simulator, but it does not pay off for the web and mobile clients. The decision is made per component, not for the whole system.

With about 50 internal users and 200–300 customers a month, the load is small: any modern backend handles it on a modest server. The real advantage of Rust here is something else: low memory use (a binary of a few tens of MB instead of hundreds with a runtime), instant start-up, good performance with thousands of open WebSocket connections for real-time tracking, and errors caught at compile time. The cost is the learning curve (ownership, lifetimes, async) and long compile times, which matter in two-day sprints.

| Component           | Technology                                               | Reason                                                                                |
|---------------------|----------------------------------------------------------|---------------------------------------------------------------------------------------|
| API (backend)       | Rust: Axum 0.8 + Tokio + SQLx                            | A single binary, low resource use, native WebSockets                                  |
| Van simulator       | Rust (shares types with the API)                         | Many simulated vans with little resource use                                          |
| Database            | MariaDB on a shared server, built by another team        | The database team delivers it; SQLx reaches it through its MySQL driver               |
| Management web      | TypeScript + Angular                                     | A framework the team already knows, with built-in forms, routing and HTTP client      |
| Public customer web | TypeScript + Angular (same project, another entry point) | Shares components and the API client                                                  |
| Driver app          | Angular PWA (same project, another entry point)          | Browser GPS, camera for QR codes and touch signature, with no second codebase         |

The web apps could be written in Rust with Leptos or Yew (compiled to WebAssembly), but the ecosystem of components and maps is much smaller and brings no noticeable efficiency to users. [ADR 0002](adr/0002-record-the-application-stack.md) records why the driver app is a PWA and not a native Kotlin app.

## Overall architecture

A single Rust backend holds the logic, the permissions and the database access. Every other part only talks to it:

- Management web (administration, purchasing, sales, accounting, logistics): REST and the tracking WebSocket.
- Public web (customers): REST for tracking without an account, pickup points and the customer area.
- Driver PWA (drivers' phones): REST for the route and deliveries, WebSocket to send positions and receive alerts.
- Van simulator: sends positions through the same WebSocket as the app.
- MariaDB database on a shared server, built by the database team; only the backend connects to it.
- External services: SMTP (Mailpit in development), Redsys in sandbox, OSRM for route times and OpenStreetMap tiles for the maps.

## Technology stack

The backend uses stable Rust (2024 edition) with Tokio as the async runtime and Axum as the web framework. Versions are pinned in `Cargo.lock` and only updated between sprints.

| Need                  | Crate                                 | Use in amaSón                                                                       |
|-----------------------|---------------------------------------|-------------------------------------------------------------------------------------|
| Async runtime         | tokio                                 | Server, periodic jobs (monthly billing, alerts)                                     |
| HTTP and WebSockets   | axum 0.8 (`ws` feature), axum-extra   | REST routes, real-time tracking channel                                             |
| Middleware            | tower-http                            | CORS, compression, traces, static files, upload limit                               |
| Database              | sqlx (mysql, TLS)                     | MariaDB access through the MySQL driver; encrypted connection                       |
| Serialization         | serde, serde_json                     | API JSON                                                                            |
| Identifiers and dates | uuid, chrono, chrono-tz               | Keys and ISO 8601 timestamps in the Europe/Madrid zone                              |
| Passwords             | argon2                                | Password hashing                                                                    |
| Sessions              | jsonwebtoken                          | Short access token + refresh token                                                  |
| Validation            | validator                             | ID numbers, emails, amounts, required fields                                        |
| Errors                | thiserror                             | An `AppError` type that turns into an HTTP response                                 |
| Logging               | tracing, tracing-subscriber           | Technical logs (separate from the business audit log)                               |
| Outgoing email        | lettre                                | SMTP delivery of external email                                                     |
| QR codes              | qrcode                                | QR code of each shipment as SVG or PNG                                              |
| Redsys payments       | hmac, sha2, des, base64               | HMAC-SHA256 signature of the requests to the virtual POS                            |
| Geometry              | geo                                   | Distance to the route for the deviation alarm                                       |
| API documentation     | utoipa + utoipa-swagger-ui            | OpenAPI generated from the code, used by the web and the app                        |
| Configuration         | dotenvy                               | Environment variables per environment                                               |

On the web client: Angular with its router and HTTP client, Leaflet with OpenStreetMap for maps, and a TypeScript client generated from the OpenAPI. For the driver PWA: Angular's service worker and web app manifest to install it, the browser's Geolocation API for GPS, the camera through `getUserMedia` with a QR decoding library, and an HTML canvas for the signature.

Shared tools: Git and GitHub (backlog and PRs), Docker Compose for local services, `cargo fmt` and `cargo clippy` required before every PR, GitHub Actions to build and run tests.

## Repository and backend structure

A single repository (monorepo) with a Cargo workspace for everything in Rust and separate folders for the web and the app. This way the simulator and the API share the same types and nobody copies structs by hand.

```text
amason/
├── Cargo.toml              # workspace
├── docker-compose.yml      # mailpit, osrm (the database is on a shared MariaDB server)
├── crates/
│   ├── domain/             # shared types: Envio, EstadoEnvio, Posicion, DTOs
│   ├── api/                # Axum server
│   │   ├── migrations/     # sqlx SQL, numbered
│   │   └── src/
│   │       ├── main.rs     # start-up, config, router
│   │       ├── error.rs    # AppError → HTTP response
│   │       ├── events/     # event bus and event recorder (ADR 0005)
│   │       ├── auth/       # login, JWT, user and permission extractor
│   │       ├── auditoria/  # audit log
│   │       ├── correo/     # mail
│   │       ├── documentos/ # documents
│   │       ├── maestros/   # customers, suppliers, items, vehicles, points
│   │       ├── pedidos/    # orders, delivery notes, invoices, payments
│   │       ├── envios/     # shipments, QR, states, rates, returns
│   │       ├── rutas/      # route assignment and calculation
│   │       ├── tracking/   # positions, WebSocket, deviation alarms
│   │       └── tareas/     # periodic jobs (charges, alerts)
│   └── simulator/          # binary that moves fake vans
└── web/                    # Angular (management web, public web and driver PWA)
```

Every backend module follows the same four layers, in separate files:

1.  `rutas.rs`: declares the module's endpoints and the permission each one requires.
2.  `handlers.rs`: reads the request, calls the service and returns JSON. No business logic.
3.  `servicio.rs`: business rules (for example, that an invoice groups delivery notes from the same customer) and writes to the audit log.
4.  `repo.rs`: SQLx queries. It is the only place that touches the database.

The shared Axum state (`AppState`) holds the connection pool, the configuration, a `tokio::sync::broadcast` channel for real-time tracking and the domain event bus (see [Domain events](#domain-events)). The first prototype only needs the `auth`, `correo` and `envios` modules; the rest are created when their sprint arrives.

## Data model

Another team builds the database from this model and the ER diagram that comes with it (39 tables in 9 areas). The provisional ER model, table by table, is in [`data-model.md`](data-model.md). It is MariaDB on a shared server; until the final tables arrive, the team works on the provisional ones with the `dev_` prefix. Primary keys are auto-increment integers. Every table has `created_at` and, when modified, `updated_at`, of type `DATETIME`. Soft delete (`active = 0`) is used instead of deleting rows, so no history is lost. Amounts are stored in cents (`INT`) to avoid rounding errors. Coordinates are stored as latitude and longitude (`DECIMAL(9,6)`), and distances are calculated in the backend.

What the database team must deliver: the tables loaded on the shared MariaDB server, made-up test data, and a database user for the application without `UPDATE` or `DELETE` permissions on the audit log.

| Table                                        | Key fields                                                                                                                                                              | Relationship                                                 |
|----------------------------------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------|--------------------------------------------------------------|
| departamento (department)                    | name (purchasing, sales, accounting, administration, logistics, delivery)                                                                                               | —                                                            |
| usuario (user)                               | corporate email, password hash, type (admin, employee, collaborator, customer, service), active                                                                         | belongs to a department (if an employee)                     |
| rol (role)                                   | name, department                                                                                                                                                        | created by the administrator                                 |
| permiso (permission)                         | code (`envios.crear`, `facturas.ver`…)                                                                                                                                  | role N–N permission; user N–N role                           |
| auditoria (audit log)                        | user, action, entity, entity id, IP, date, data before, data after (JSON)                                                                                               | inserts only, never modified                                 |
| mensaje (message)                            | sender, subject, body, type (internal, external), delivery status                                                                                                       | N recipients (mensaje_destinatario)                          |
| contacto_confianza (trusted contact)         | email, name, status (requested, approved, rejected)                                                                                                                     | points to a customer or supplier                             |
| carpeta / documento (folder / document)      | name, path on disk, size, MIME type, owner                                                                                                                              | hierarchical folders; permissions per folder and role        |
| cliente (customer)                           | tax ID / national ID, name, type (individual, company), billing mode (immediate, fixed date), billing day, max. instalments (1–3)                                       | 1–N orders and shipments                                     |
| proveedor (supplier)                         | tax ID, name, contact                                                                                                                                                   | 1–N items                                                    |
| articulo (item)                              | name, price, weight, stock, minimum stock, own product                                                                                                                  | from a supplier                                              |
| pedido (order)                               | customer, date, net amount, taxes, total, status                                                                                                                        | N lines (pedido_linea: item, quantity, price)                |
| albaran (delivery note)                      | number, delivery date                                                                                                                                                   | 1–1 with an order                                            |
| factura (invoice)                            | number, date, total, status (pending, paid, overdue)                                                                                                                    | groups N delivery notes from one customer                    |
| pago (payment)                               | amount, method (cash, card, Redsys, instalment), instalment number, date                                                                                                | of an invoice or a shipment                                  |
| tarifa (rate)                                | type (letter, parcel), max. weight, max. size, price                                                                                                                    | configured from administration                               |
| punto_recogida (pickup point)                | name, address, location, own or external, commission %, active                                                                                                          | created by the super admin                                   |
| envio (shipment)                             | tracking code, QR, customer company, sender, recipient, weight, size, amount to collect on delivery, PIN (if high value)                                                | optional: order; return → envio_original                     |
| estado_envio (shipment status)               | status, date, user, location, comment                                                                                                                                   | N per shipment (full history)                                |
| vehiculo (vehicle)                           | plate, type (motorbike, van, truck), max. load kg, max. volume, required licence, mileage, MOT and next service, status (active, broken down, in the workshop, retired) | —                                                            |
| repartidor (driver)                          | user, driving licences (A, B, C), available                                                                                                                             | N vehicle assignments                                        |
| asignacion_vehiculo (vehicle assignment)     | vehicle, driver, date, origin (automatic, manual, rescue), status (proposed, confirmed, cancelled)                                                                      | history of who drives each vehicle each day                  |
| mantenimiento_vehiculo (vehicle maintenance) | type (service, MOT, repair), workshop, start and end dates, mileage, cost, invoice (document), status (scheduled, in the workshop, finished, cancelled)                 | of a vehicle; optional: the incident that caused it          |
| incidencia_vehiculo (vehicle incident)       | type (breakdown, puncture, accident, out of fuel, other), origin (app button, automatic detection, manager), location, status (open, rescue in progress, resolved)      | vehicle, driver and affected route; rescue route and vehicle |
| ruta (route)                                 | date, vehicle, driver, status (proposed, confirmed, in progress, closed), deviation threshold in metres                                                                 | N stops                                                      |
| parada (stop)                                | order, shipment or pickup point, estimated time, actual time, original route if reassigned                                                                              | of a route                                                   |
| posicion (position)                          | vehicle, location, speed, date                                                                                                                                          | many per route; purged after 30 days                         |
| entrega (delivery)                           | shipment, signature (image), ID number, name, date, location                                                                                                            | 1–1 with a delivered shipment                                |
| alerta (alert)                               | type (low stock, unpaid, deviation, invalid ID, cancellation, breakdown, stopped vehicle, upcoming service), entity, read                                               | addressed to a role                                          |
| configuracion (configuration)                | key, value                                                                                                                                                              | thresholds, default terms, opening hours                     |
| event (event log)                            | type, data (JSON), actor, date                                                                                                                                          | inserts only; written by the event recorder (ADR 0005)       |

The `servicio` (service) type of `usuario` is for accounts that are not people, such as the simulator. It does not log in with a password.

Shipment states, proposed by the team: `registrado → pagado → en_almacen → asignado → en_reparto → entregado` (registered → paid → in the warehouse → assigned → out for delivery → delivered), with exits to `en_punto_recogida` (at a pickup point), `cancelado` (cancelled) and `incidencia` (incident). A return is a new shipment with its own QR code and a reference to the original one.

## REST API and WebSockets

The API is REST with JSON under `/api/v1`, documented with OpenAPI at `/api/docs`. Every route requires a token except login, public tracking, active pickup points and the Redsys notification. Errors follow one format: `{ "codigo": "PERMISO_DENEGADO", "mensaje": "…" }` with the matching HTTP status code (400, 401, 403, 404, 409, 422, 500).

### Date format

Every date and time sent through the API and the WebSockets is ISO 8601 text with seconds precision and the Madrid UTC offset (Europe/Madrid zone): `2026-12-11T11:46:00+01:00` in winter and `+02:00` in summer. The backend always accepts and returns this format, and the database stores them as `DATETIME` in UTC.

| Method and route                                                                                                          | Use                                                                        | Permission                  |
|---------------------------------------------------------------------------------------------------------------------------|----------------------------------------------------------------------------|-----------------------------|
| POST /auth/login · POST /auth/refresh                                                                                     | Log in with the corporate email                                            | public                      |
| GET/POST/PATCH /users, /roles, /permissions                                                                               | Manual management of users and permissions                                 | admin or head of department |
| GET /audit-log?user=&entity=&from=                                                                                   | Activity log                                                               | head of department          |
| GET/POST /messages · GET /messages/{id}                                                                                   | Inbox and sending of internal and external mail                            | employee                    |
| POST /trusted-contacts · PATCH /trusted-contacts/{id}                                                               | Request and approval of external contacts                                  | manager                     |
| GET/POST /folders · POST /documents (multipart) · GET /documents/{id}/download                                         | Document management                                                        | per folder permission       |
| CRUD /customers, /suppliers, /items, /vehicles, /pickup-points                                                    | Master data                                                                | per department              |
| CRUD /orders · POST /orders/{id}/delivery-note                                                                                | Orders and delivery notes                                                  | sales                       |
| POST /invoices (list of delivery notes) · POST /invoices/{id}/payment-link                                                 | Manual invoicing and payment link                                          | accounting                  |
| POST /shipments · GET /shipments/{id} · POST /shipments/{id}/cancel · POST /shipments/{id}/return                               | Shipment lifecycle                                                         | logistics or customer       |
| POST /warehouse/scan (QR code)                                                                                           | Returns the shipment and the proposed vehicle                              | logistics                   |
| POST /routes/propose?date= · PATCH /routes/{id} (confirm or reorder)                                                      | Routes proposed and confirmed by the manager                               | logistics manager           |
| GET /driver/todays-route · POST /deliveries                                                                                 | Today's route and delivery with signature, ID and PIN                      | driver                      |
| GET /public/tracking/{code} · GET /public/pickup-points                                                          | Tracking without an account and pickup point map                           | public                      |
| POST /payments/redsys/notification                                                                                           | Payment confirmation from the POS                                          | public, verified signature  |
| GET /alerts · GET /dashboard/today                                                                                             | Alerts and daily dashboard                                                 | per role                    |
| GET/POST /fleet/vehicles/{id}/maintenance · POST /fleet/assignments/propose?date= · PATCH /fleet/assignments/{id} | Maintenance, MOT and daily vehicle assignment                              | logistics manager           |
| POST /incidents · PATCH /incidents/{id}/rescue                                                                       | Breakdown report from the app and adjustment or cancellation of the rescue | driver · logistics manager  |

### Real time over WebSocket

When any WebSocket opens, the client's first message is a JSON text with its token: `{"token": "<jwt>"}`. If the token is missing or invalid, the server closes the connection. The simulator reads its token from the `SIMULATOR_TOKEN` environment variable.

- `/ws/positions` (in): the driver PWA or the simulator sends `{vehicle, lat, lon, speed, timestamp}` every 5 seconds, with `timestamp` in the date format above. The exact protocol is in [ADR 0003](adr/0003-position-websocket-protocol.md).
- `/ws/tracking` (out): the logistics dashboard receives positions, deviation alarms and status changes.
- `/ws/driver` (out): urgent alerts to the driver PWA, such as an order cancelled during delivery or a new return to pick up.
- The public web polls tracking over REST every 30 seconds; it does not need a WebSocket.

If the PWA loses its connection, it keeps positions and deliveries in the browser (IndexedDB) and sends them when it reconnects, with the original time in the same format.

**Simulator token.** The simulator uses a service account (`usuario` of type `servicio`) with a role that only has the permission to send positions. The backend issues its token, which is stored in `SIMULATOR_TOKEN`. What it sends is recorded in the audit log under that account, and if the token leaks it is enough to deactivate the account.

## Domain events

Modules talk to each other through domain events on the API's in-process bus ([ADR 0005](adr/0005-domain-event-bus.md)). A module publishes an event once something has happened, any module subscribes to the events it needs, and a recorder keeps every event in the event log (the `event` table). Events are defined once in `domain::events`. Vehicle positions are not events: they keep their own channel ([ADR 0003](adr/0003-position-websocket-protocol.md)).

Every event has this shape, with the date format above:

```json
{
  "type": "shipment.status_changed",
  "data": {"shipment_id": 42, "from": "in_warehouse", "to": "out_for_delivery"},
  "actor": "logistics@amason.com",
  "occurred_at": "2026-12-14T11:45:00+01:00"
}
```

`actor` is the email of the user or service account that caused the event, or `null` when the system acts on its own. Ids are the database ids of the records involved.

| Type                      | Data                                                                                                 | Published by                    | Listened to by                                                              |
|---------------------------|------------------------------------------------------------------------------------------------------|---------------------------------|-----------------------------------------------------------------------------|
| `user.logged_in`          | none                                                                                                 | login (USR-01)                  | event log                                                                   |
| `user.login_failed`       | `email`                                                                                              | login (USR-01)                  | event log                                                                   |
| `message.sent`            | `message_id`, `from`, `to`                                                                           | mail (COM-01, COM-03)           | event log                                                                   |
| `document.downloaded`     | `document_id`                                                                                        | documents (DOC-01)              | event log                                                                   |
| `shipment.registered`     | `shipment_id`, `tracking_code`                                                                       | shipments (ENV-01)              | event log                                                                   |
| `shipment.status_changed` | `shipment_id`, `from`, `to` (values of the shipment `status` column)                                 | shipments (ENV-02)              | event log, logistics panel (`/ws/tracking`)                                 |
| `shipment.cancelled`      | `shipment_id`, `during_delivery`                                                                     | shipments (ENV-02)              | event log, routes (remove the stop), driver PWA (`/ws/driver`, APP-04)      |
| `route.confirmed`         | `route_id`, `vehicle`, `driver`                                                                      | routes (RUT-02)                 | event log, driver PWA                                                       |
| `vehicle.deviated`        | `vehicle`, `route_id`, `distance_m`                                                                  | tracking (TRK-02)               | event log, logistics panel                                                  |
| `vehicle.broke_down`      | `vehicle`, `route_id`, `lat`, `lon`, `origin` (`app_button`, `automatic_detection` or `manager`)     | fleet incidents (FLT-03)        | event log, automatic rescue (FLT-04), logistics panel                       |
| `route.rescued`           | `route_id`, `rescue_route_id`, `rescue_vehicle`, `stops_moved`                                       | automatic rescue (FLT-04)       | event log, logistics panel, the rescue driver's PWA                         |
| `delivery.completed`      | `shipment_id`                                                                                        | deliveries (APP-03)             | event log, shipments (status to `delivered`)                                |

A new event is added to this table and to `domain::events` in the same PR.

## Security, permissions and audit

Permissions are always checked in the backend, never only in the interface. Every route declares the permission it needs, and an Axum extractor (`UsuarioAutenticado`) rejects the request with 403 if the user does not have it. Login and permissions belong to the API.

- **Authentication.** Passwords with Argon2id. A 15-minute JWT access token and an 8-hour refresh token (one working day), stored in an HttpOnly, Secure cookie on the web and in the driver PWA. Temporary lock after 5 failed attempts.
- **Permissions.** User → roles → permissions model. No permission is granted automatically: the administrator creates the roles and each head of department assigns the roles of their department. The backend prevents a head from granting permissions over another department's data.
- **Department rule.** Sales cannot access accounting's billing documents. Accounting can see whether a shipment is delivered, paid or returned, but not its route or the vehicle's position. Customer service can see tracking.
- **Collaborators.** A pickup point can only receive shipments, register returns, charge for them and print labels.
- **Audit.** Each module's service writes to `auditoria` in the same transaction as the change, with the data before and after. The table only accepts inserts (the application's database role has no `UPDATE` or `DELETE` on it). Heads of department can query it.
- **Database.** Only the backend has the database credentials, which live in environment variables and never in the code or the repository.
- **Documents.** Files are stored on the API server, outside the public folder, with a UUID name. They are only downloaded through the API, which checks the folder permission and logs the access.
- **Data protection (GDPR and LOPDGDD).** HTTPS for all traffic. ID numbers and signatures only visible to logistics and administration. GPS positions are deleted after 30 days. A customer's data can be exported and deleted on request. Public tracking only shows status, approximate route and estimated time, never the name or full address.
- **ID validation.** The letter of the Spanish ID (DNI, also NIE) is checked with the modulo 23 algorithm. If it does not match, an alert is created and the delivery is not closed.
- **High-value shipments.** Above a configurable threshold, the shipment has a 6-digit PIN that is emailed to the recipient. The driver enters it in the app to close the delivery.

## Integrations

Every external integration sits behind a Rust trait with two implementations: the real one and a fake one for development and tests. This way the team works without depending on external services.

**Corporate mail.** Internal mail never leaves the system: it is the `mensaje` table, with addresses such as name@amason.com. External mail is sent over SMTP with `lettre`, only if the recipient is approved in `contacto_confianza`. If not, the API returns 409. In development, SMTP points to Mailpit, which captures emails and shows them in a web page without sending them. Receiving external email (IMAP) is left for a later phase. Until then, requests for new contacts come in through a form on the public web.

**Payments with Redsys.** The Redsys test environment (sandbox) is used for the whole project. The backend creates the payment request, signs it with HMAC-SHA256 (key derived with 3DES from the order number, as Redsys requires) and redirects to the POS. Redsys confirms the payment by calling `/payments/redsys/notification`. The backend verifies the signature before marking the payment as collected. It is used to pay for shipments, returns and the payment links of pending invoices.

**Maps and routes.** Maps with Leaflet and OpenStreetMap tiles. Addresses are converted to coordinates (geocoding) only once, when the customer or the shipment is created, with Nominatim, respecting its limit of one request per second, and the result is stored. Distances and times between stops are calculated with OSRM in our own container with the Andalusia map, at no cost per request.

**Warehouse scanners.** QR scanners that work as a keyboard (USB or Bluetooth) type the code into a field of the management web. They need no specific integration. In the driver PWA, the phone's camera reads the QR code through the browser.

**Excel import (optional).** An `amason-importar` command reads Excel files with the `calamine` crate and creates customers and items. It is in the product backlog and depends on the customer sending a sample Excel file and confirming that they want to migrate.

## Routes, assignment and simulator

The system proposes and a person confirms. This meets both what logistics asked for (automation) and what the boss and management asked for (manual control of every step). Nothing goes out for delivery without the manager's confirmation.

**Assignment in the warehouse.** When a QR code is scanned, the backend picks the proposed vehicle with these rules, in this order:

1.  Discards vehicles in service and unavailable drivers.
2.  Discards vehicles whose remaining load or volume cannot take the parcel (a motorbike cannot carry 50 kg).
3.  Of the rest, picks the one whose existing stops are closest to the destination (distance calculated in the backend).
4.  The screen shows the proposed vehicle in large type. The operator accepts it or picks another.

**Route calculation.** For each vehicle, the order of stops is calculated with the nearest-neighbour algorithm followed by a 2-opt improvement, using the OSRM time matrix. With dozens of stops per van and 10 vans, it takes under a second in Rust. If time allows, it can be replaced by a route solver with time windows. The estimated time of each stop = departure + OSRM times + a configurable fixed time per delivery. Once confirmed, the route has fixed stops that the driver cannot skip in the app.

**Load check before leaving.** When loading the vehicle in the warehouse, before starting the route, the driver scans in the PWA the QR code of every parcel assigned to the route, to check that all of them are on board and none belongs to another route (RF-53). If a parcel of the route is missing or a scanned parcel is not on it, the app does not let the driver start the route until the load matches or the manager authorises the start, and the logistics manager receives an alert (RF-54).

**Deviation alarm.** With each position received, the backend calculates the distance to the route line (`geo` crate). If it exceeds the route's threshold (2 km by default, configurable up to 10 km) for more than 2 minutes in a row, an alert is created and sent to the logistics dashboard. The minimum time avoids false alarms caused by poor GPS.

**Cancellation during delivery.** When a shipment in the `en_reparto` state is cancelled, its stop is removed from the route and an urgent alert is sent through `/ws/driver`. The app shows it full screen with a sound and blocks the delivery of that QR code.

**Simulator.** The `simulator` binary of the workspace. It reads the day's confirmed routes from the API and, for each vehicle, moves along the OSRM geometry at a realistic speed, sending its position to `/ws/positions` every 5 seconds, just like the real app, authenticated with `SIMULATOR_TOKEN`. Options: `--vehicles 10`, `--speed 10` to speed up time and `--deviation van-3` to force a deviation and show the alarm. It is the first thing logistics wants to see, so it is built from sprint 1, with fixed routes while route calculation does not exist.

**Fleet and breakdowns.** The system keeps each vehicle's record (mileage, MOT and next service) and its maintenance history. A vehicle in the workshop or broken down cannot be assigned, and the manager is alerted a few days before each service or MOT.

- **Daily assignment.** Every morning the system proposes a vehicle for each available driver, based on their driving licence (A motorbike, B van, C truck) and the expected load. The manager confirms or changes it, and everything is kept in the assignment history.
- **Stranded driver.** Detected in two ways: the driver presses "I'm stranded" in the app, or the vehicle has been stopped for more than X minutes away from a stop (X configurable) and the app asks the driver. The vehicle becomes broken down, shows in red on the dashboard map and the manager receives an alert.
- **Automatic rescue.** The system picks the nearest available vehicle with capacity, hands it the pending stops, recalculates its route and the estimated times customers see, and alerts the rescue driver in the PWA. The broken-down vehicle stays out of service until the manager returns it to service. The manager sees everything on the dashboard and can change or undo it.

The rescue is the only exception to the rule "the system proposes, the person confirms": with parcels stuck in the street, waiting for a confirmation would delay every delivery on that route.

## Deployment, environments and performance

The API, the web and the supporting services fit on a single small server with Docker Compose. The database is not on that server: it is on the shared MariaDB server.

**Environments.**

- **Development:** `docker compose up` starts Mailpit and OSRM. The API connects to the shared MariaDB server through `DATABASE_URL`. The API runs with `cargo run` and the web with the Angular development server (`ng serve`). A seed script fills the database with made-up data (customers, items, 10 vans, shipments).
- **Demo:** the same Compose on a server, with the API built in release mode, the web built as static files served by Caddy (which also handles HTTPS) and Redsys in sandbox. The database stays on the shared MariaDB server.
- **Production (if adopted):** same as the demo, with daily backups of the documents folder kept for 30 days. Database backups depend on whoever runs the shared MariaDB server **(to decide)**.

**Recommended server.** 2 vCPU, 4 GB of RAM and 40 GB of disk. The Rust API uses about 30–50 MB of RAM; OSRM with the Andalusia map is what uses the most memory. The API's Docker image is built in two stages and the final one has no compiler, so it weighs a few tens of MB.

**Performance targets.**

| Indicator                                  | Target                                                     |
|--------------------------------------------|------------------------------------------------------------|
| API response (normal queries)              | \< 200 ms for 95 % of requests                             |
| Delay from a position to the dashboard     | \< 2 s                                                     |
| Proposal of the day's routes (10 vehicles) | \< 5 s                                                     |
| Concurrent users                           | 50 employees + customers checking tracking                 |
| Management web                             | Usable on a basic laptop with a current browser            |
| Driver PWA                                 | Current Chrome on Android or Safari on iOS, with GPS and a touch screen, over HTTPS |

**Quality.** Service tests run against in-memory repositories behind a trait, as the mail module does, and against MariaDB once the `dev_` tables are reachable. GitHub Actions runs `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` on every PR; if it fails, it is not merged.

## Implementation plan and risks

Three two-day sprints, 5 people, with the final delivery on December 18, 2026. Product Owner: Carlosmr-10. Scrum Master: Tore. The whole team develops. The full backlog is on GitHub, split by milestones.

| Sprint | Dates              | Goal                                                                                                                                                                                                                                                  |
|--------|--------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| 1      | December 11 and 14 | Foundation: Cargo workspace, Docker Compose, MariaDB connection, login, roles and permissions, and test data. An employee logs in on the web with their role, uses internal mail, and the dashboard shows the simulated vans on the map. |
| 2      | December 15 and 16 | Logistics creates a shipment with its QR code, the customer tracks it on the public web without an account, and external mail, documents and the audit log work. |
| 3      | December 17 and 18 | Final demo deployed: confirmed routes, delivery with signature and ID in the driver PWA, and fleet breakdowns with automatic rescue. |

Payments with Redsys, invoicing, commissions, reports, vehicle maintenance, alerts and everything marked *could* wait in the product backlog: they come back only if a sprint finishes early.

| Risk                                                                    | Effect                                                  | Mitigation                                                                                                               |
|-------------------------------------------------------------------------|---------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------|
| Rust learning curve                                                     | The backend falls behind and blocks the web and the app | First sprint with a complete module template the rest copy; OpenAPI and a fake server so the web and the app do not wait |
| Slow compilation                                                        | Fewer iterations in two-day sprints                     | `cargo check` day to day, build cache in CI, small modules                                                               |
| Load of sprints 2 and 3                                                 | Not everything fits before December 18                  | Re-plan with the real velocity of sprint 1; low-priority issues go first                                                 |
| Shared database server                                                  | Without access to it there is no development or demo    | Check the classroom network before the demo; tests use in-memory repositories                                            |
| Customer ambiguities (migration, automation, delivery note and invoice) | Work that has to be redone                              | The three questions go to the next meeting; the design supports both answers                                             |
| Unknown geographic scope                                                | OSRM and routes sized wrongly                           | Start with Málaga and Andalusia; ask whether there are national or international shipments                               |
| Redsys                                                                  | Complex integration                                     | Sandbox only; a trait with a fake implementation until sprint 3                                                          |
