# Technical specification – amaSón management software

Version 3 · December 15, 2026 · Tore

## Changes from the December 11 version

This version aligns the specification with what is already built on `dev` and with the decisions taken since December 11, and lists the client requirements that were missing, pending the Product Owner's approval.

- **Team roles:** Tore is the Product Owner and jgargal98 the Scrum Master.
- **Data model:** [`data-model.md`](data-model.md) describes the shared database as it is, after the database team normalised it. Table, column and state names are in English, and the table in [Data model](#data-model) uses them.
- **Table prefix:** the tables of `dev` carry the lowercase `dev_` prefix and the tables of `prod` have none, in the one shared database ([ADR 0007](adr/0007-environments-mail-and-documents.md)).
- **Errors:** the error body uses English keys, `{"code": "...", "message": "..."}` ([ADR 0004](adr/0004-api-error-format.md)).
- **Backend modules:** the folder and file names in the backend are in English (`mail/`, `documents`, `routes.rs`, `service.rs`...).
- **Mail:** external mail goes out and comes in through the project's Gmail account (SMTP and IMAP), because the free sending services need a paid domain ([ADR 0007](adr/0007-environments-mail-and-documents.md)). Mailpit stays for local development.
- **Documents:** files are stored on an FTP server in the deployment, as the teacher requires ([ADR 0007](adr/0007-environments-mail-and-documents.md)). An environment without an FTP password keeps them on a local disk volume.
- **Deployment:** the `dev` environment runs on a Google Cloud VM with Docker Compose and Caddy at `amason-dev.duckdns.org` ([ADR 0007](adr/0007-environments-mail-and-documents.md)). `prod` runs on a second Google Cloud VM with the same Compose ([`deployment.md`](deployment.md)). Oracle Cloud ([ADR 0006](adr/0006-deploy-on-oracle-cloud-always-free.md)) is not used for now.
- **Public tracking page:** plain HTML, CSS and JavaScript in `web/public/track/`, with no build step, reading `GET /api/v1/public/tracking/{code}`.
- **Sessions and permissions:** a new [Sessions and tokens](#sessions-and-tokens) section describes the login as built (token lifetimes, refresh cookie, lock), the endpoints the clients still need (`/auth/me`, `/auth/logout`, `/auth/password`), the simulator token and the permission each WebSocket requires, and a [catalogue of permission codes](#permission-catalogue).
- **Marketplace and collaborators:** the online store is also a marketplace where approved outside sellers publish their products. A new [Marketplace and collaborators](#marketplace-and-collaborators) section describes logistics and sales collaborators and how each one is admitted, as the PO approved on December 15.
- **Requirements pending PO approval:** a new section lists what the client asked for in the meetings that this document did not cover yet, and the points to confirm. None of it is in scope until the PO approves it.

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
| Public tracking page | Plain HTML, CSS and JavaScript in `web/public/track/`     | No build step; it only reads `GET /api/v1/public/tracking/{code}`                     |
| Driver app          | Angular PWA (same project, another entry point)          | Browser GPS, camera for QR codes and touch signature, with no second codebase         |

The web apps could be written in Rust with Leptos or Yew (compiled to WebAssembly), but the ecosystem of components and maps is much smaller and brings no noticeable efficiency to users. [ADR 0002](adr/0002-record-the-application-stack.md) records why the driver app is a PWA and not a native Kotlin app.

## Overall architecture

A single Rust backend holds the logic, the permissions and the database access. Every other part only talks to it:

- Management web (administration, purchasing, sales, accounting, logistics): REST and the tracking WebSocket.
- Public web (customers): REST for tracking without an account, pickup points, the customer area and the online store with its marketplace.
- Driver PWA (drivers' phones): REST for the route and deliveries, WebSocket to send positions and receive alerts.
- Van simulator: sends positions through the same WebSocket as the app.
- MariaDB database on a shared server, built by the database team; only the backend connects to it.
- External services: the project's Gmail account for external mail (SMTP to send, IMAP to receive; Mailpit in local development), an FTP server for documents, Redsys in sandbox, OSRM for route times and OpenStreetMap tiles for the maps.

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
| Outgoing email        | lettre                                | SMTP delivery of external email through the project's Gmail account                 |
| Incoming email        | IMAP client (crate chosen in #150)    | Reading external mail from the project's Gmail account over IMAP                    |
| QR codes              | qrcode                                | QR code of each shipment as SVG or PNG                                              |
| Redsys payments       | hmac, sha2, des, base64               | HMAC-SHA256 signature of the requests to the virtual POS                            |
| Geometry              | geo                                   | Distance to the route for the deviation alarm                                       |
| API documentation     | utoipa + utoipa-swagger-ui            | OpenAPI generated from the code, used by the web and the app                        |
| Configuration         | dotenvy                               | Environment variables per environment                                               |

On the web client: Angular with its router and HTTP client, Leaflet with OpenStreetMap for maps, and a TypeScript client generated from the OpenAPI. For the driver PWA: Angular's service worker and web app manifest to install it, the browser's Geolocation API for GPS, the camera through `getUserMedia` with a QR decoding library, and an HTML canvas for the signature.

Shared tools: Git and GitHub (backlog and PRs), Docker Compose for local services and for the deployed environments, `cargo fmt` and `cargo clippy` required before every PR, GitHub Actions to build and run tests.

## Repository and backend structure

A single repository (monorepo) with a Cargo workspace for everything in Rust and one folder for the Angular application, which serves every client. This way the simulator and the API share the same types and nobody copies structs by hand.

```text
amason/
├── Cargo.toml              # workspace
├── docker-compose.yml      # local services: mailpit (the database is on a shared MariaDB server)
├── crates/
│   ├── domain/             # shared types: events, mail, tracking, dates
│   ├── api/                # Axum server
│   │   └── src/
│   │       ├── main.rs     # start-up, config, router
│   │       ├── error.rs    # AppError → HTTP response
│   │       ├── events/     # event bus and event recorder (ADR 0005)
│   │       ├── auth/       # user and permission extractor (login.rs, jwt.rs, credentials.rs beside it)
│   │       ├── users/      # users and roles
│   │       ├── audit.rs    # audit log
│   │       ├── mail/       # internal and external mail
│   │       ├── documents.rs # folders and documents
│   │       ├── master_data/ # customers, vehicles and pickup points
│   │       ├── shipments.rs # shipment registration, rate and QR
│   │       ├── tracking/   # positions and WebSockets
│   │       └── ...         # still to build: orders, routes, fleet, periodic jobs
│   └── simulator/          # binary that moves fake vans
├── web/                    # Angular (management web, public web and driver PWA)
│   └── public/track/       # public tracking page: plain HTML, CSS and JS, no build
└── infra/                  # deployment: Compose and Caddy (deploy/), Google Cloud (gcp/), Oracle, not used for now (terraform/)
```

Every backend module follows the same four layers, in separate files:

1.  `routes.rs`: declares the module's endpoints and the permission each one requires.
2.  `handlers.rs`: reads the request, calls the service and returns JSON. No business logic.
3.  `service.rs`: business rules (for example, that an invoice groups delivery notes from the same customer) and writes to the audit log.
4.  `repo.rs`: SQLx queries. It is the only place that touches the database.

Small modules that do not need the four layers yet (`audit.rs`, `documents.rs`) live in a single file until they grow. The `mail/` module is the reference for the four layers.

The shared Axum state (`AppState`) holds the connection pool, the configuration, a `tokio::sync::broadcast` channel for real-time tracking and the domain event bus (see [Domain events](#domain-events)). The rest of the modules are created when their sprint arrives.

## Data model

The database is described in [`data-model.md`](data-model.md): 61 tables and 17 views, InnoDB and `utf8mb4`. That file is the source of truth for tables and columns; this section only summarises it. It runs on the shared MariaDB server, and one database serves both `dev` and `prod`. Table, column and state names are in English. Most primary keys are auto-increment integers. Dates with a time are `DATETIME`, and the tables that need them have `created_at` and `updated_at`. Data that other data gives is not stored: a view (`v_shipment`, `v_invoice`…) exposes it. Soft delete (`active = 0`) is used instead of deleting rows in the tables that have the column, so no history is lost. Amounts are stored in cents (`INT`, columns ending in `_cents`) to avoid rounding errors. Coordinates are stored as latitude and longitude (`DECIMAL(9,6)`), and distances are calculated in the backend.

**Table prefix.** Both environments share one database, so the tables of each environment need a different name: the tables of `dev` carry the lowercase `dev_` prefix (`dev_shipment`) and the tables of `prod` have no prefix (`shipment`) ([ADR 0007](adr/0007-environments-mail-and-documents.md)). The API takes the prefix from `DB_TABLE_PREFIX` (`dev_` in `dev`, empty in `prod`) and does not start if it is missing.

What the database team must deliver: the tables loaded on the shared MariaDB server, made-up test data, and a database user for the application without `UPDATE` or `DELETE` permissions on the audit log.

| Area | Table | Key fields | Relationship |
|---|---|---|---|
| Users and permissions | `department` | name, description | 1–N users; the head is a user with `is_department_head` |
| | `app_user` | corporate email, password hash, type (`admin`, `employee`, `collaborator`, `customer`, `service`), active, failed login attempts, locked until | belongs to a department (if an employee) |
| | `role` | name, department, created by | created by the administrator |
| | `permission` | code (`shipments.create`, `invoices.read`…), department | role N–N permission (`role_permission`); user N–N role (`user_role`, with who assigned it) |
| | `audit_log` | user, action, target table and record, IP, date, old and new data (JSON) | inserts only, never modified |
| | `activity_log` | user, kind (`started`, `abandoned`, `failed`), block, process, detail, date | superadmin log; inserts only, never customers |
| | `event` | type, data (JSON), actor, date | log of domain events; the API does not write it yet |
| | `setting` | key, value | thresholds, default terms, opening hours |
| Mail | `message` | sender, subject, body, status (`draft`, `sent`, `error`); internal or external in `v_message` | N recipients (`message_recipient`, `to` or `cc`) and N attachments (`message_attachment`) |
| Documents | `folder` / `document` | name, file path, size, MIME type, owner | hierarchical folders; permissions per folder and role (`folder_permission`: view, edit) |
| Master data | `customer` | tax ID, name, type (`individual`, `company`), payment mode (`immediate`, `fixed_date`), payment day, max. instalments (1–3), postal code, coordinates; province in `v_customer` | 1–N orders and shipments |
| | `supplier` | tax ID, name, contact | 1–N products |
| | `product` | reference, name, price, VAT, weight, stock, minimum stock, own product | from a supplier |
| Sales and billing | `customer_order` | number, customer, date, channel, status; net amount, taxes and total in `v_customer_order` | N lines (`order_line`: product, quantity, price, VAT) |
| | `delivery_note` | number, delivery date | 1–1 with an order; optional: the invoice that groups it |
| | `invoice` | number, issue and due dates, total, instalments, voided; status (`pending`, `paid`, `overdue`, `voided`) in `v_invoice` | groups N delivery notes from one customer |
| | `payment` | amount, method (`cash`, `card`, `redsys`, `bank_transfer`), instalment number, status, Redsys reference | of an invoice or a shipment |
| Shipments | `rate` | type (`letter`, `parcel`), max. weight and size, price | configured from administration |
| | `pickup_point` | name, address, location, own or external, commission %, active | created by the super admin; opening hours in `pickup_point_hours`, commissions in `commission` |
| | `warehouse` / `warehouse_sector` | name, address, location / code, capacity in parcels | a warehouse has N sectors; a sector holds N shipments |
| | `shipment` | tracking code, QR, customer, sender, recipient, weight, size, amount to collect, declared value, PIN hash (if high value), warehouse sector; status and estimated arrival in `v_shipment` | optional: order; return → `original_shipment_id` |
| | `shipment_status_history` | status, date, user, location, comment | N per shipment (full history) |
| | `complaint` | customer, shipment or order, channel, description, status | customer claims |
| Fleet | `vehicle` | plate, type (`motorbike`, `van`, `truck`), max. load and volume, mileage, MOT (`inspection_date`) and next service, status (`active`, `broken_down`, `in_workshop`, `decommissioned`) | make and model in `vehicle_model`, required licence in `vehicle_type`; all in `v_vehicle` |
| | `driver` | user, available | licences (A, B, C) in `driver_license`; N vehicle assignments |
| | `vehicle_assignment` | vehicle, driver, date, origin (`automatic`, `manual`, `rescue`), status (`proposed`, `confirmed`, `cancelled`) | history of who drives each vehicle each day |
| | `vehicle_maintenance` | type (`service`, `inspection` for the MOT, `repair`), workshop, dates, mileage, cost, invoice (document), status | of a vehicle, or of the incident that caused it |
| | `vehicle_incident` | type (`breakdown`, `flat_tire`, `accident`, `out_of_fuel`, `other`), origin (`app_button`, `automatic_detection`, `manager`), location, status (`open`, `rescue_in_progress`, `resolved`) | of a route, or of a vehicle without one; rescue route. Vehicle and driver in `v_vehicle_incident` |
| Routes and delivery | `route` | status (`proposed`, `confirmed`, `in_progress`, `closed`), deviation threshold in metres, trace | of a vehicle assignment, which gives its date, vehicle and driver (`v_route`); N stops |
| | `route_stop` | order, type, shipment or pickup point, estimated and actual time, status, original route if reassigned | of a route |
| | `vehicle_position` | route or vehicle, location, speed, simulated or not, date | many per route; purged after 30 days |
| | `delivery` | shipment, driver, signature (image path), ID number and whether it is valid, PIN verified, location, date | 1–1 with a delivered shipment |
| Alerts | `alert` | type (low stock, unpaid, deviation, invalid ID, cancellation in delivery, breakdown, stopped vehicle, upcoming maintenance…), target, message, read | addressed to a department or a user |

**Gaps in the database (to decide with the database team).**

- `app_user` has no column to invalidate the tokens of one user (`token_version`), which logout everywhere and password changes would need (see [Requirements pending PO approval](#requirements-pending-po-approval)).
- There are no tables for collaborators, their admission or the marketplace agreements. The proposal for the database team is in [Marketplace and collaborators](#marketplace-and-collaborators).

Shipment states, as in the database: `registered → paid → in_warehouse → assigned → out_for_delivery → delivered`, with exits to `at_pickup_point`, `cancelled` and `incident`. A return is a new shipment with its own QR code and a reference to the original one.

## REST API and WebSockets

The API is REST with JSON under `/api/v1`, documented with OpenAPI at `/api/docs`. Every route requires a token except login, public tracking, active pickup points and the Redsys notification. Errors follow one format: `{"code": "PERMISSION_DENIED", "message": "…"}` ([ADR 0004](adr/0004-api-error-format.md)) with the matching HTTP status code (400, 401, 403, 404, 409, 422, 500). A request without a valid access token gets 401, and a valid token without the permission the route needs gets 403. How tokens are issued and renewed is in [Sessions and tokens](#sessions-and-tokens).

### Date format

Every date and time sent through the API and the WebSockets is ISO 8601 text with seconds precision and the Madrid UTC offset (Europe/Madrid zone): `2026-12-11T11:46:00+01:00` in winter and `+02:00` in summer. The backend always accepts and returns this format, and the database stores them as `DATETIME` in UTC.

| Method and route                                                                                                          | Use                                                                        | Permission                  |
|---------------------------------------------------------------------------------------------------------------------------|----------------------------------------------------------------------------|-----------------------------|
| POST /auth/login · POST /auth/refresh · POST /auth/logout                                                                 | Log in with the corporate email, renew the access token, log out           | public                      |
| GET /auth/me · POST /auth/password                                                                                        | The logged-in user with their permissions; change their own password       | employee                    |
| GET/POST/PATCH /users, /roles, /permissions                                                                               | Manual management of users and permissions                                 | admin or head of department |
| GET /audit-log?user=&entity=&from=&before= · GET /audit-log/export?format=csv\|pdf                                   | Activity log; the same filters exported as one CSV or PDF file (up to 5,000 entries) | head of department          |
| GET /superadmin/activity-log?user=&block=&kind=&from=&before= · GET /superadmin/activity-log/export · POST /activity-log/events | Superadmin log of processes started and abandoned and of failures, with PDF export (up to 5,000 entries); employees report what they start and abandon | `superadmin.log` (the administrator does not pass it); the report, any employee |
| GET/POST /messages · GET /messages/{id}                                                                                   | Inbox and sending of internal and external mail                            | employee                    |
| GET/POST /folders · POST /documents (multipart) · GET /documents/{id}/download · DELETE /documents/{id}                | Document management                                                        | per folder permission       |
| CRUD /customers, /suppliers, /items, /vehicles, /pickup-points                                                    | Master data                                                                | per department              |
| POST /delivery-notes · POST /invoices                                                                                    | A delivery note or an invoice filled in by hand: the API draws its PDF and saves it in Documents | `billing.issue` (administration) |
| CRUD /orders · POST /invoices/{id}/payment-link                                                                          | Orders and payment link of an invoice                                      | sales, administration       |
| POST /shipments · GET /shipments/{id} · POST /shipments/{id}/cancel · POST /shipments/{id}/return                               | Shipment lifecycle                                                         | logistics or customer       |
| POST /warehouse/scan (QR code)                                                                                           | Returns the shipment and the proposed vehicle                              | logistics                   |
| POST /routes/propose?date= · PATCH /routes/{id} (confirm or reorder)                                                      | Routes proposed and confirmed by the manager                               | logistics manager           |
| GET /driver/todays-route · POST /driver/todays-route/start (scanned QR codes)                                                | Today's route, and its start after the load check                          | driver                      |
| POST /driver/todays-route/stops/{id}/close (done with the QR code, or failed with a reason)                                 | Closes the current stop, without proof of delivery until APP-03            | driver                      |
| POST /deliveries                                                                                                            | Delivery with signature, ID and PIN                                        | driver                      |
| GET /public/tracking/{code} · GET /public/pickup-points                                                          | Tracking without an account and pickup point map                           | public                      |
| POST /payments/redsys/notification                                                                                           | Payment confirmation from the POS                                          | public, verified signature  |
| GET /alerts · GET /dashboard/today                                                                                             | Alerts and daily dashboard                                                 | per role                    |
| GET/POST /fleet/vehicles/{id}/maintenance · POST /fleet/assignments/propose?date= · PATCH /fleet/assignments/{id} | Maintenance, MOT and daily vehicle assignment                              | logistics manager           |
| POST /incidents · PATCH /incidents/{id}/rescue                                                                       | Breakdown report from the app and adjustment or cancellation of the rescue | driver · logistics manager  |

### Real time over WebSocket

When any WebSocket opens, the client's first message is a JSON text with its token: `{"token": "<jwt>"}`. If the token is missing or invalid, the server closes the connection with code 1008. Each socket requires a permission: `/ws/tracking` needs `tracking.view`, and `/ws/positions` needs `tracking.positions.send` (the simulator's token or a driver's access token). The server also closes the socket with code 1008 when the token expires: the client gets a new access token with `POST /auth/refresh` and reconnects. The simulator reads its token from the `SIMULATOR_TOKEN` environment variable.

- `/ws/positions` (in): the driver PWA or the simulator sends `{vehicle, lat, lon, speed, timestamp}` every 5 seconds, with `timestamp` in the date format above. The exact protocol is in [ADR 0003](adr/0003-position-websocket-protocol.md).
- `/ws/tracking` (out): the logistics dashboard receives positions, deviation alarms and status changes.
- `/ws/driver` (out): urgent alerts to the driver PWA, such as an order cancelled during delivery or a new return to pick up.
- The public tracking page (`web/public/track/`) polls `GET /api/v1/public/tracking/{code}` every 30 seconds; it does not need a WebSocket.

If the PWA loses its connection, it keeps positions and deliveries in the browser (IndexedDB) and sends them when it reconnects, with the original time in the same format.

**Simulator token.** The simulator uses a service account (an `app_user` of type `service`) with a role that only has the permission to send positions. The backend issues its token with `api --issue-simulator-token <USER_ID>`, which only works for an active `service` account whose only permission is `tracking.positions.send`, and the token is stored in `SIMULATOR_TOKEN`. It lasts 30 days, so the copy kept in each environment's secret store does not stop working overnight, and it is issued again before it expires. The API checks on every message that the account is still active. What it sends is recorded in the audit log under that account, and if the token leaks it is enough to deactivate the account.

## Domain events

Modules talk to each other through domain events on the API's in-process bus ([ADR 0005](adr/0005-domain-event-bus.md)). A module publishes an event once something has happened, any module subscribes to the events it needs, and a recorder keeps every event in the event log (kept in memory until the API writes the `event` table, [#89](https://github.com/Clanker-Ratch/amasOn-mono/issues/89)). Events are defined once in `domain::events`. Vehicle positions are not events: they keep their own channel ([ADR 0003](adr/0003-position-websocket-protocol.md)).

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

Permissions are always checked in the backend, never only in the interface. Every route declares the permission it needs. The `EmployeeAccess` extractor rejects with 401 a request without a valid access token or from an inactive user, and `RequirePermission<P>` (or `EmployeeAccess::allows`) rejects it with 403 if the user's roles do not grant the permission. An active user of type `admin` passes every check (PO decision, 2026-12-16): the administrator sees every section and can do everything, with no role needed. `CurrentUser` adds the user's email for the services that show it. Login and permissions belong to the API.

- **Authentication.** Passwords with Argon2id. A 15-minute JWT access token and an 8-hour refresh token (one working day). The details are in [Sessions and tokens](#sessions-and-tokens).
- **Permissions.** User → roles → permissions model, with the codes in the [permission catalogue](#permission-catalogue). No permission is granted automatically: the administrator creates the roles and each head of department assigns the roles of their department. The backend prevents a head from granting permissions over another department's data.
- **Department rule.** Billing belongs to administration (also called management), which does the accounting: only it issues and reads delivery notes and invoices (`billing.issue`), and sales cannot access them. Accounting can see whether a shipment is delivered, paid or returned, but not its route or the vehicle's position. Customer service can see tracking.
- **Collaborators.** A collaborator only acts in the areas it was admitted to (see [Marketplace and collaborators](#marketplace-and-collaborators)). A pickup point can only receive shipments, register returns, charge for them and print labels. A seller can only manage its own products and sales.
- **Audit.** Each module's service writes to `audit_log` in the same transaction as the change, with the data before and after. The table only accepts inserts (the application's database role has no `UPDATE` or `DELETE` on it). Heads of department can query their department's activity, and the administrator all of it. They can export what they query as CSV or PDF, and the export itself is recorded in the log.
- **Superadmin log.** Above the administrator there is the superadmin, a role that holds `superadmin.log`; being an administrator is not enough. The activity log (`activity_log`) records, for every employee and administrator but never for customers, the processes they start and abandon (reported by the web and the app through `POST /activity-log/events`) and the failed procedures (every request that ends in a server error is recorded with the person and the block of the API it belongs to). Only the superadmin reads it, filtered by person, block, event and date, and exports it as PDF; the export is recorded in `audit_log`. Like `audit_log`, the table only accepts inserts.
- **Database.** Only the backend has the database credentials, which live in environment variables and never in the code or the repository. In the deployed environments, every secret (database URL, JWT secret, simulator token, DuckDNS token, mail credentials) is kept in the cloud's secret store and written to the server's environment file when the app starts.
- **Documents.** Files have UUID names. Local development uses a private directory. Deployed environments can use the document FTP server with explicit FTPS. Downloads go through the API, which checks the folder permission and logs the access.
- **Data protection (GDPR and LOPDGDD).** HTTPS for all traffic. ID numbers and signatures only visible to logistics and administration. GPS positions are deleted after 30 days. A customer's data can be exported and deleted on request. Public tracking only shows status, approximate route and estimated time, never the name or full address.
- **ID validation.** The letter of the Spanish ID (DNI, also NIE) is checked with the modulo 23 algorithm. If it does not match, an alert is created and the delivery is not closed.
- **High-value shipments.** Above a configurable threshold, the shipment has a 6-digit PIN that is emailed to the recipient. The driver enters it in the app to close the delivery.

### Sessions and tokens

Only users of type `employee` and `admin` log in. Customers and collaborators do not have an account yet: customers follow their shipment with its tracking code (see [Requirements pending PO approval](#requirements-pending-po-approval)).

**Login.** `POST /api/v1/auth/login` receives `{"email", "password", "client"}`. The email is trimmed and checked to look like an address; the password must not be empty and is at most 1024 bytes. The answer is `{"access_token", "expires_in", "refresh_token"}` with `Cache-Control: no-store`. A wrong email, a wrong password, an inactive user and a locked account all get the same 401, and the API checks a password hash even when the email does not exist, so the answer does not tell which emails exist.

**Lock.** After 5 failed attempts in a row, the account is locked for 15 minutes. While it is locked, even the right password gets 401. A successful login resets the counter.

**Tokens.** JWT signed with HS256 and `JWT_SECRET` (at least 32 bytes, a different one in each environment, kept in the secret store). Claims: `sub` (user id), `iss` (`amason-api`), `exp` and `purpose`, which keeps each kind of token for its own use:

| Purpose | Lifetime | Used for |
|---|---|---|
| `access` | 15 minutes | `Authorization: Bearer <token>` on every REST request, and the first message of a WebSocket |
| `refresh` | 8 hours (one working day) | Only `POST /auth/refresh`, which returns a new access token |
| `simulator` | 30 days | Only `/ws/positions` (see [Simulator token](#real-time-over-websocket)) |

**Web and driver PWA.** Both are the same Angular application and send `"client": "web"`. The refresh token then never reaches JavaScript: it comes in the `amason_refresh` cookie (HttpOnly, Secure, `SameSite=Strict`, path `/api/v1/auth/refresh`). The access token is kept only in memory, never in `localStorage` or `sessionStorage`. On start, and when a request gets 401, the client calls `POST /auth/refresh` once (the browser sends the cookie) and repeats the request; if the refresh also fails, it goes to the login page. Clients that are not a browser, such as scripts and tests, send `"client": "mobile"` and receive the refresh token in the body. The default, when `client` is missing, is `web`.

**Current user.** `GET /auth/me` returns `{"id", "email", "name", "department", "is_department_head", "type", "permissions"}`, where `permissions` is the list of codes the user's roles grant. The web uses it to show the menu and to guard the screens; the API checks the permissions again on every request.

**Logout.** `POST /auth/logout` deletes the refresh cookie. The access token stays valid until it expires (15 minutes at most).

**Passwords.** At least 10 characters and at most 1024 bytes, for new users and for changes. `POST /auth/password` receives `{"current_password", "new_password"}`. A wrong current password gets 422 `WRONG_PASSWORD` (not 401, so the client does not take it for an expired session) and counts towards the lock; a short new one gets 422 `WEAK_PASSWORD`. The change goes to the audit log without the hash. Deactivating a user blocks their tokens at once, because the API checks on every request and every refresh that the user is still active. Whether a password change or reset also ends the user's other sessions is pending the PO (see [Requirements pending PO approval](#requirements-pending-po-approval)).

### Permission catalogue

A permission code is `<module>.<action>` in English, and it is one row of the `permission` table. A new code is added to this table, to the database and to the route that checks it in the same PR. The web uses the same codes that `GET /auth/me` returns, never codes of its own.

| Code | Allows | Where it is checked |
|---|---|---|
| `billing.issue` | Create delivery notes and invoices by hand (administration) | `POST /delivery-notes`, `POST /invoices` |
| `customers.manage` | Create, edit and deactivate customers | `/customers` |
| `fleet.manage` | Create, edit and deactivate vehicles | `/vehicles` |
| `settings.manage` | Create and edit pickup points | `/pickup-points` |
| `superadmin.log` | Read and export the superadmin activity log; the administrator does not pass it, a role must grant it | `/superadmin/activity-log` |
| `shipments.manage` | Register, cancel and return shipments | `/shipments` |
| `shipments.view_delivery` | See whether a shipment is delivered, without its route | `GET /shipments/{id}` |
| `routes.drive` | See the driver's own route of today, start it, close its stops and see its return pickups | `/driver/todays-route`, `GET /driver/returns` |
| `tracking.view` | See the live map | `/ws/tracking` |
| `tracking.positions.send` | Send vehicle positions | `/ws/positions` |

A permission that belongs to a department only works for the employees of that department, even if a role of another one grants it. A permission that several departments need has no department: today `tracking.view`, for logistics and customer service.

Some routes do not use a code: internal mail is open to every employee, documents use the folder permissions (`folder_permission`), the audit log is for heads of department, and user and role management is for the administrator and the heads of department. The administrator passes every check except `superadmin.log`, so `GET /auth/me` lists every code for them but that one.

## Integrations

Every external integration sits behind a Rust trait with two implementations: the real one and a fake one for development and tests. This way the team works without depending on external services.

**Corporate mail.** Internal mail never leaves the system: it is the `message` table, with addresses such as name@amason.com. External mail goes through the project's Gmail account: it is sent over SMTP with `lettre`, only to accounts registered as collaborators: the recipient must be the email of an active `app_user` of type `collaborator`, and if not, the API returns 409. Internal mail has no such limit. There is no list of approved contacts: the collaborator's account is the approval. Replies and new mail from outside are read from the same account over IMAP: the API checks the inbox every minute and delivers each message to the internal mailbox named after the `+` in the address it was sent to (for example, `<account>+sales@gmail.com` goes to sales), reading each message only once. Anyone outside may write in, with or without an account (PO, December 16), and every message is delivered, also when Gmail could not authenticate its sender, as happens with some Google Workspace domains (issue 197). A message is attributed to a registered user's account (and so appears in their sent folder and is readable by them) only when Gmail authenticated its sender (DMARC, or SPF or DKIM for the domain in `From`). Otherwise it is stored with no sender account, but its `from` keeps the address written in the message, so an unauthenticated message can show a colleague's address. Gmail is used because the free sending services (such as Resend) need a domain of our own, and the project has none. Its credentials (an app password) are a secret of each environment, never in the repository. In local development, SMTP points to Mailpit, which captures emails and shows them in a web page without sending them.

**Document storage (FTP).** The teacher requires a real FTP server. The API reads and writes documents behind a storage trait. Local development uses `DOCUMENT_STORAGE_DIR`. The FTP backend defaults to explicit FTPS with certificate validation. Plain FTP requires an explicit configuration change. See [ADR 0008](adr/0008-document-storage-over-ftps.md).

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

**Load check before leaving.** When loading the vehicle in the warehouse, before starting the route, the driver scans in the PWA the QR code of every parcel assigned to the route, to check that all of them are on board and none belongs to another route. If a parcel of the route is missing or a scanned parcel is not on it, the app does not let the driver start the route until the load matches or the manager authorises the start, and the logistics manager receives an alert.

**Deviation alarm.** With each position received, the backend calculates the distance to the route line (`geo` crate). If it exceeds the route's threshold (2 km by default, configurable up to 10 km) for more than 2 minutes in a row, an alert is created and sent to the logistics dashboard. The minimum time avoids false alarms caused by poor GPS.

**Cancellation during delivery.** When a shipment in the `out_for_delivery` state is cancelled, its stop is removed from the route and an urgent alert is sent through `/ws/driver`. The app shows it full screen with a sound and blocks the delivery of that QR code.

**Simulator.** The `simulator` binary of the workspace. It reads the day's confirmed routes from the API and, for each vehicle, moves along the OSRM geometry at a realistic speed, sending its position to `/ws/positions` every 5 seconds, just like the real app, authenticated with `SIMULATOR_TOKEN`. Options: `--vehicles 10`, `--speed 10` to speed up time and `--deviation van-3` to force a deviation and show the alarm. It is the first thing logistics wants to see, so it is built from sprint 1, with fixed routes while route calculation does not exist.

**Fleet and breakdowns.** The system keeps each vehicle's record (mileage, MOT and next service) and its maintenance history. A vehicle in the workshop or broken down cannot be assigned, and the manager is alerted a few days before each service or MOT.

- **Daily assignment.** Every morning the system proposes a vehicle for each available driver, based on their driving licence (A motorbike, B van, C truck) and the expected load. The manager confirms or changes it, and everything is kept in the assignment history.
- **Stranded driver.** Detected in two ways: the driver presses "I'm stranded" in the app, or the vehicle has been stopped for more than X minutes away from a stop (X configurable) and the app asks the driver. The vehicle becomes broken down, shows in red on the dashboard map and the manager receives an alert.
- **Automatic rescue.** The system picks the nearest available vehicle with capacity, hands it the pending stops, recalculates its route and the estimated times customers see, and alerts the rescue driver in the PWA. The broken-down vehicle stays out of service until the manager returns it to service. The manager sees everything on the dashboard and can change or undo it.

The rescue is the only exception to the rule "the system proposes, the person confirms": with parcels stuck in the street, waiting for a confirmation would delay every delivery on that route.

## Marketplace and collaborators

The online store (amaSón store) is also a **marketplace**: besides the company's own items, outside sellers publish and sell their products on it. Logistics and the marketplace are separate areas. Following the modular design principle, each area has its own tables and backend module, so either one can be removed without touching the other. The Product Owner approved this section on December 15, 2026.

**Collaborators.** A collaborator is an outside person or company that works with amaSón in logistics, in sales or in both. Any customer can apply to become one. Each area has its own admission process, and the two run separately: being admitted to one does not admit the collaborator to the other.

| Kind | Who | Admission | Decided by |
|---|---|---|---|
| Logistics collaborator | A driver or a pickup point | The collaborator applies for each service (`driver` or `pickup_point`) and logistics reviews the application. A shop applies to be a pickup point through a public form with its tax ID, name, address, opening hours and capacity | Logistics manager |
| Sales collaborator (seller) | A person or company that sells through our website | Validation of the collaborator and negotiation of an agreement (commission, payout day, start date and signed contract) | Administration |
| Both | The same collaborator | Both processes, each on its own | Each area for its part |

**Selling.** Only a seller with an agreement in force can publish products. Each sale keeps the commission of the agreement in force at that moment. When an agreement is suspended or terminated, the seller's products stop being sold.

**Payouts.** The seller receives the sale price minus the commission, and when depends only on its sales volume. A seller with occasional sales is paid for each sale as soon as the end customer confirms receipt. A seller above a monthly volume threshold, kept in `setting`, is paid once a month on the payout day of its agreement.

**Delivery.** amaSón Logistics delivers the marketplace orders. The marketplace talks to logistics only through the API, as any other client would, so the two areas stay separate.

**Supervision.** Every action of a collaborator, and every decision about one, goes to the audit log, and management supervises the marketplace through it. Administration, with higher permissions, can at any moment withdraw a collaborator's permissions, suspend an agreement or take any product off the marketplace. Those actions are recorded too.

**Data model.** The database team receives this proposal, which keeps the shared part in one table and each area in its own tables:

- `collaborator`: individual or company, unique tax ID, legal and trade name, contact details, address, IBAN for payouts and active. Rows are never deleted. Each `app_user` of type `collaborator` belongs to one (`app_user.collaborator_id`), and a company can have several users.
- Logistics: `logistics_application` (collaborator, service, status `pending`, `approved`, `rejected` or `revoked`, reviewer, date and reason). An outside driver is a `driver` whose user is a collaborator with an approved driver application. `pickup_point` points to its collaborator; an own point has none.
- Sales: `sales_agreement` (status `negotiating`, `agreed`, `rejected`, `suspended` or `terminated`, commission, payout day, dates, signed contract, who negotiated it) and `sales_negotiation_step` (each proposal of the negotiation). Items get the `marketplace` ownership and the seller, and each order line keeps the seller's commission.
- New alert types: a pending logistics application, for the logistics manager, and a change in a negotiation, for administration.

**Permissions.** The logistics manager approves applications with `logistics.collaborators.approve`, and administration negotiates agreements with `marketplace.agreements.manage`. They join the [permission catalogue](#permission-catalogue) in the PR that adds the routes that check them.

## Requirements pending PO approval

The client asked for the following in the meetings, and this specification did not cover them yet. They are written here so the Product Owner can review them. Each one has the status **Pending PO approval**: nobody starts one until the PO approves it and it has an issue. Once approved, a requirement moves into the section of the document it belongs to, and its row is removed from this list. Some need new tables or columns, which are agreed with the database team first.

Priority is a proposal (must, should, could), for the PO to confirm.

### To add

| Area | Requirement | Proposed priority | Status |
|---|---|---|---|
| Users | A super administrator role above the administrator. Only a super administrator can create or change another super administrator. | must | Pending PO approval |
| Users | Administration can reset a user's password; the user must change it at the next login. Both actions go to the audit log. | must | Pending PO approval |
| Documents | Heads of department can read the documents of every department, and edit only those of their own. | must | Pending PO approval |
| Documents | A document can be linked to a customer, an order or an employee, and found by name, type or linked record. | should | Pending PO approval |
| Documents | Deleting a document sends it to a trash, where it can be restored for one week before it is removed for good. | should | Pending PO approval |
| Mail | Incoming external mail goes through a basic rule-based spam check (blocked words, links, repeated sender). | must | Pending PO approval |
| Master data | Employee records: first name, last name, email, ID number, address, phone, photo, department and status (active or inactive), linked to the user account when there is one. Deactivating an employee deactivates the account. Personal data needs the administration permission. | must | Pending PO approval |
| Master data | Create, search, edit and deactivate suppliers and items. An item has a name, description, size, weight, price, manufacturer, supplier, stock and minimum stock. Only purchasing and administration edit them. | must | Pending PO approval |
| Master data | Lists of customers, suppliers, items and employees with search, combinable filters (for items, price and stock), sorting and pagination. | must | Pending PO approval |
| Master data | The customer record also has first name, last name and photo. | must | Pending PO approval |
| Orders and billing | An order has several items and can leave in several packages; phone orders are registered the same way. Order states: in preparation, prepared, shipped, out for delivery, received, problem. | should | Pending PO approval |
| Orders and billing | Delivery notes and invoices are filled in by hand (number, dates, customer, lines, VAT and notes). The API draws a one-page PDF and keeps it in the shared "Delivery notes" or "Invoices" folder of Documents, which holders of `billing.issue` can read, and writes it to the audit log. The administration department issues them with `billing.issue`, and the administrator too. | should | Approved by the PO (2026-12-16) |
| Orders and billing | Claims, refunds and cancellations linked to a shipment or an order. A refund is the price minus the shipping cost. | should | Pending PO approval |
| Warehouse | Stock is calculated from entry and exit movements. Scanning a QR code at the warehouse entry records the entry. | should | Pending PO approval |
| Warehouse | Alert to purchasing when an item goes below its minimum stock, configurable per item. | should | Pending PO approval |
| Warehouse | A lost or damaged parcel is recorded as an incident on its shipment. | should | Pending PO approval |
| Customers | Without an account, using only the tracking code, a customer can cancel a shipment that is not delivered yet and request a return of a delivered one. Cancelling a shipment out for delivery alerts the driver. | must | Pending PO approval |
| Customers | The public tracking page shows the van on a map when fewer than 7 stops remain before the customer's stop, and hides it once delivered. Only the van is shown, never other stops or addresses. | should | Pending PO approval |
| Customers | The customer gets an email when their shipment changes status or its estimated time changes noticeably, triggered by the `shipment.status_changed` event. | should | Pending PO approval |
| Dashboard | The management dashboard shows delivery effectiveness (delivered against failed). | should | Pending PO approval |
| Routes | Administration can add, remove or move stops on a confirmed route. If a new stop is far off the route, the system warns without blocking, recalculates the estimated times and alerts the driver. | should | Pending PO approval |
| Routes | Return pickups go on the same route as deliveries. | should | Pending PO approval |
| Fleet | Vehicle maintenance and breakdowns (already in [Fleet and breakdowns](#routes-assignment-and-simulator)) are part of this delivery. | must | Pending PO approval |
| Driver PWA | Recipient absent: the driver records the attempt and the recipient is notified. After 2 attempts the parcel goes back to the warehouse. | should | Pending PO approval |
| Driver PWA | Another person can receive the parcel if authorised, with their ID number typed or scanned. Without a signature the delivery is not closed. | should | Pending PO approval |
| Driver PWA | Messages to the driver from the management web, not only cancellation alerts. | should | Pending PO approval |
| Pickup points | Each point has a maximum capacity and opening hours. A parcel left more than 3 days at a point goes back to the warehouse. | must | Pending PO approval |
| Pickup points | A screen for the shop: see only its own parcels, receive them by scanning the QR code and hand them over with ID number and signature. | should | Pending PO approval |
| Returns | The customer requests the return with a reason (does not work, wrong item, broken, found it cheaper). The return shipping is paid before pickup; until then, the driver PWA and the pickup point cannot accept it. | must | Pending PO approval |

### To confirm with the PO

These were mentioned without enough detail, or they conflict with what this document says. The PO decides whether they go in and how.

| Topic | Question |
|---|---|
| Staff management | Does anything of schedules, holidays, contracts or payroll go in? If it does, a calendar per employee and contracts stored as documents would be the minimum. |
| Purchasing | Purchase orders to suppliers and own stock: do they go in? |
| Accounting | Income, expenses, budgets and taxes: do they go in? If they do, issued and received invoices and a VAT summary would be the minimum. |
| Invoices | Manual (decided 2026-12-16). Linking them to orders and payments stays open. |
| Payments | Cash, card, instalments and an accumulated monthly charge, and Redsys for every payment? |
| Customer history | A full history per customer in the first version? |
| Document versions | Is a version history of each document needed? |
| Return deadline | The client mentioned 3 days from reception; the law gives 14. |
| Return labels | Who puts the QR label on a return: the driver, who carries it printed and sticks it on at pickup, or the customer? If it is the driver, who prints it and when? |
| Route deviation | The client mentioned about 50 km; this document says 2 km by default and 10 km at most. At least allow configuring it up to 50 km. |
| Long stops | A stop timer the driver starts, instead of detecting a stopped vehicle automatically? |
| Estimated time | Estimated by distance, as the client described, instead of OSRM times? |
| Fleet | The client has 10 vans of 500 kg and 15 drivers. Keep motorbikes, trucks and licence types? |
| Automatic rescue | Was it asked for by the client? If not, it moves to the product backlog. |
| Parcel reception | "Register parcel reception" in the driver app: is it the load check before leaving, or something else? |
| Driver and customer chat | Is it needed? |
| Order management panel | What does an "automated order management panel" mean for the client? |
| Backups | Daily backups of the database: who runs them? |
| Customer login | Do customers log in (customer account area, PUB-03), or do they only follow their shipment with the tracking code? Until the PO decides, only employees and administrators log in. The marketplace needs customers to apply as collaborators and collaborators to log in, so it depends on this answer. |
| Collaborator screens | What does each collaborator see: a seller panel for products, sales and payouts, the pickup point screen, the driver PWA for outside drivers? |
| Seller payout threshold | What monthly sales volume moves a seller from a payout per sale to a monthly payout, and is it measured in sales or in euros? |
| Ending sessions | Should a password change or reset end the user's other sessions at once? It needs a `token_version` column in `app_user` that goes into every token and is checked on each request. Without it, the other sessions end when their refresh token expires (8 hours at most). |

## Deployment, environments and performance

The API, the web and the supporting services fit on a single small server per environment with Docker Compose. The database is not on that server: it is on the shared MariaDB server, and both environments use the same one (see [Data model](#data-model)). Everything is free: no paid cloud resources and no paid domain.

**Environments.**

- **Local development:** `docker compose up` starts Mailpit. The API connects to the shared MariaDB server through `DATABASE_URL`, runs with `cargo run`, and the web runs with the Angular development server (`ng serve`). OSRM joins the local Compose when route calculation is built. A seed script fills the database with made-up data (customers, items, 10 vans, shipments).
- **`dev`:** built from the `dev` branch and running at `https://amason-dev.duckdns.org`. Because Oracle Cloud had no free ARM capacity in Madrid, it runs on one Google Cloud VM (`e2-medium`: 2 vCPU and 4 GB, `europe-southwest1`, paid by the free trial credit) with a static IP. Only ports 80 and 443 (web) and 21 and 30000-30009 (FTP) are open; SSH goes only through Google's IAP tunnel. The VM is described with Terraform in `infra/gcp` and its secrets are in Google Secret Manager ([ADR 0007](adr/0007-environments-mail-and-documents.md), [`deployment.md`](deployment.md)).
- **`prod`:** built from `main`, on a second Google Cloud VM like `dev` (`infra/gcp`), at `https://amas0n.duckdns.org`. Until the `prod` tables exist it reads the `dev_` ones, so its data is the same as `dev`'s ([`deployment.md`](deployment.md)).

**How an environment runs.** The Compose file in `infra/deploy` runs Caddy (automatic HTTPS with Let's Encrypt and routing of `/api` and `/ws` to the API), the API built in release mode, the web built as static files, NATS JetStream (running but not used yet: the event bus is in process, [ADR 0005](adr/0005-domain-event-bus.md)) and the simulator, which only starts when the environment has a `SIMULATOR_TOKEN`. The document FTP server (vsftpd, explicit FTPS with Caddy's certificate) only starts when the environment has an FTP password, and then the API stores documents on it. Each environment has a free DuckDNS name that the server points at its own IP. Redsys stays in sandbox.

**Deploy.** GitHub Actions builds the images (ARM64 and AMD64) only when their sources change and publishes them to the GitHub Container Registry (GHCR), then moves the environment's tag. It never connects to the servers: each server checks its tag every 2 minutes, reads its secrets and restarts what changed. Moving `prod` needs the Scrum Master's approval.

**Backups.** Daily backups of the documents for 30 days once `prod` exists. Database backups depend on whoever runs the shared MariaDB server **(to decide)**.

**Server size.** 2 vCPU and 4 GB of RAM, like the `dev` VM. The Rust API uses about 30–50 MB of RAM; OSRM with the Andalusia map is what will use the most memory. The API's Docker image is built in two stages and the final one has no compiler, so it weighs a few tens of MB.

**Performance targets.**

| Indicator                                  | Target                                                     |
|--------------------------------------------|------------------------------------------------------------|
| API response (normal queries)              | \< 200 ms for 95 % of requests                             |
| Delay from a position to the dashboard     | \< 2 s                                                     |
| Proposal of the day's routes (10 vehicles) | \< 5 s                                                     |
| Concurrent users                           | 50 employees + customers checking tracking                 |
| Management web                             | Usable on a basic laptop with a current browser            |
| Driver PWA                                 | Current Chrome on Android or Safari on iOS, with GPS and a touch screen, over HTTPS |

**Quality.** Service tests run against in-memory repositories behind a trait, as the mail module does, and against MariaDB once the development tables are reachable. GitHub Actions runs `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` for the Rust workspace, and Prettier, the build and the tests for the web, on every PR; if it fails, it is not merged.

## Implementation plan and risks

Three two-day sprints, 5 people, with the final delivery on December 18, 2026. Product Owner: Tore. Scrum Master: jgargal98. The whole team develops. The full backlog is on GitHub, split by milestones.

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
