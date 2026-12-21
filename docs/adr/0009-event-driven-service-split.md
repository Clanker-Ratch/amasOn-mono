# 0009. Split the API into services connected by events over NATS JetStream

- **Status:** Accepted
- **Date:** 2026-12-16 (accepted on 2026-12-17 at the Sprint 3 meeting)
- **Issue:** #272

## Context

The backend is one Rust process (ADR 0002) whose modules talk through an in-process event bus (ADR 0005). Since then the system has grown: authentication, master data, billing, shipments with live tracking, a public store, mail over SMTP and IMAP, and documents over FTPS (ADR 0007, ADR 0008). Three things push us to separate them now:

- The public store, the internal management tools and the logistics side have different users, different load and different security needs. A fault in one (a slow IMAP poll, a stuck FTP upload) should not stop the others.
- Mail, document storage and monitoring are side effects of business events. They do not need to be called by the code that causes the event.
- The team is split by role (backend, services and infrastructure, data, frontend) and works on separate parts in parallel.

NATS JetStream already runs in each environment's Compose file but nothing uses it (specification, *How an environment runs*). The in-process bus loses events on restart and cannot reach another process.

Constraints: delivery on 18 December, one external MariaDB for `dev` and `prod` run by the database team (`dev_` prefix in `dev`, no prefix in `prod`, ADR 0007), free infrastructure, and a single VM per environment.

## Decision

Split the API into three public services, an authentication service and four internal ones. Services communicate through events on NATS JetStream and, for browsers, through REST and WebSockets. Everything stays in this repository as crates of the Cargo workspace, with shared types in `domain`.

### Services

| Service | Owns | Public HTTP |
|---|---|---|
| `auth-service` | login, refresh, logout, password, users, roles, permissions | `/api/v1/auth/*`, `/api/v1/users/*`, `/api/v1/roles/*` |
| `management-api` | customers, workers, suppliers, items, orders, delivery notes, invoices, document metadata, audit log | `/api/v1/management/*` |
| `shipments-api` | shipments, routes, daily assignment, rescue, fleet, driver PWA endpoints, public tracking and pickup points | `/api/v1/shipments/*`, `/api/v1/public/tracking/*` (no login), `/ws/positions` (external GPS from the driver PWA), `/ws/tracking`, `/ws/driver` |
| `public-api` | store and marketplace, cart, customer area (including GDPR export and deletion), Redsys payment notification | `/api/v1/store/*`, `/api/v1/customer/*` |
| `mail-service` | the `message` table, SMTP sending, IMAP polling | none |
| `files-service` | FTPS storage of documents | none |
| `simulator` | simulated vans and their positions | none |
| `monitoring` | health checks, metrics, alerts | none (internal dashboard behind the management web) |

Decisions inside this table:

- **Store and marketplace are one module** in `public-api`. A marketplace product is a product with another seller, so it needs no separate service.
- **`public-api` touches no shipment tables.** It publishes `order.placed` and `payment.confirmed`; `shipments-api` creates the shipment.
- **Public tracking belongs to `shipments-api`**, because it only reads shipment data. `public-api` does not proxy it. The public page `/track` calls `GET /api/v1/public/tracking/{code}` and Caddy routes that path to `shipments-api`, which answers without login.
- **The simulator is an internal service.** It has no public port and no token: it publishes `vehicle.position` directly to NATS. `/ws/positions` stays in `shipments-api` only for real GPS sent by the driver PWA, and requires `tracking.positions.send`.
- **One `auth-service`** because every part uses the same login. It is the only issuer of tokens.

### Public entry points

The only public entry is Caddy on 443 (and 80 for the certificate). The file server is not exposed: only `files-service` reaches it, over the internal Compose network. Everything else lives on the internal Compose network too.

```
 BROWSERS (one Angular app, one /login, redirect by role from the JWT)
   public: /store /customer /track /pickup-points
   internal: /login -> /driver | /app/shipments | /app
        |
        v
 +-----------------------------------------------------------+
 | Caddy :443 (only public port; :80 for certificates)       |
 |  /                          -> web                        |
 |  /api/v1/auth|users|roles   -> auth-service               |
 |  /api/v1/management         -> management-api             |
 |  /api/v1/shipments          -> shipments-api              |
 |  /api/v1/public/tracking    -> shipments-api (no login)   |
 |  /api/v1/store|customer     -> public-api                 |
 |  /ws/positions|tracking|driver -> shipments-api           |
 |  /ws/notifications          -> the API of the user's area |
 +-----------------------------------------------------------+
        |   internal Compose network, no published ports
        v
 auth-service   management-api   shipments-api   public-api
      |               |               |               |
      +-------- NATS JetStream stream AMASON ---------+
      |               |               |               |
 mail-service    files-service     monitoring      simulator
      |               |          (reads all)     (vehicle.position)
    Gmail        FTPS server
 (SMTP/IMAP)     (internal only)

 Every service -> external MariaDB (shared account, own tables)
```

### Frontend

The frontend does not split with the backend. It stays the single Angular application of ADR 0002, served by the `web` container, with one route tree (`web/src/app/app.routes.ts` today: `/login`, `/app`, `/driver`, `/pickup-points`).

- **One login for every internal user.** `/login` is the only sign-in page. It calls `auth-service` (`POST /api/v1/auth/login`) and receives one JWT valid for all areas. The page is part of the Angular app, not served by `auth-service`, which only exposes the API. Serving HTML from it would duplicate the app's styles, routing and PWA shell.
- **Redirect by role.** After login the app reads the department and the permission codes of the token and opens the user's home area, unless a `returnUrl` is present and allowed:

| Token | Area opened |
|---|---|
| department Drivers, or permission `driver.route.view` | `/driver` (driver PWA) |
| department Logistics, or permission `shipments.manage` | `/app/shipments` (logistics panel) |
| any other employee or administrator | `/app` (management) |
| customer accounts, if the PO approves them | `/customer` |

  The exact codes come from the permission catalogue in the specification. If a user matches several rows, the order is driver, logistics, management, and the menu of each area still shows only what the user may open.
- **Areas are paths, not subdomains.** Each environment has one DuckDNS name, so the areas live under one host. This is what the web does today and it keeps a single cookie and a single token. Subdomains per area can come later with a wildcard certificate; they would not change the services.
- **Guards still decide.** `authGuard` sends visitors without a session to `/login?returnUrl=...`, and `accessGuard` checks the area. The APIs check permissions again on every request, so the redirect is a convenience, not a security boundary.
- **Public web is separate.** The store, the customer area, `/track` and `/pickup-points` need no internal login and call `public-api` and `shipments-api` through the public routes.
- **One socket for notifications.** The web opens one `/ws/notifications` for the area the user is in (see above).

### Languages of the public web

The public web (store, customer area, `/track`) is available in Spanish and English. The internal areas stay in Spanish. The rules:

- **Store and customer area (Angular).** Use Angular's built-in `@angular/localize`, which is part of the framework and needs no new library. The build produces one compiled bundle per language, served under `/es/` and `/en/`. A compiled build has no runtime translation cost and each URL has one language, which helps search engines and shared links.
- **Public tracking `/track` (plain HTML, CSS and JS, no build).** The page loads `es.json` or `en.json` with its texts and fills the page from the browser. The language comes from a `lang` value in the same cookie and from the `/es/` or `/en/` prefix of the path.
- **First visit.** Caddy redirects `/` to `/es/` or `/en/` by the `Accept-Language` header, with Spanish as the default. A language selector in the header switches the prefix and stores the choice in a cookie, which wins over the header on later visits.
- **APIs return codes, not text.** Shipment statuses, error codes (ADR 0004) and reasons are stable codes. The frontend translates them with its own dictionary. This also keeps `shipments-api` and `public-api` free of presentation text.
- **Product names and descriptions** need translated content. A new table `product_translation` (`product`, `language`, `name`, `description`) is owned by `public-api`, which fills it from the product data and serves it. The API chooses the language from `Accept-Language` and falls back to Spanish when a translation is missing. The database team must create the table. The Android app's `text`, `text_translation` and `image_translation` tables are not reused: they serve another application with another access path.
- **Emails to customers** (`shipment.delivered`, `shipment.cancelled`) need the customer's language. `mail-service` receives it in the event (`language`), taken from the `Accept-Language` or the `lang` chosen when the order was placed. If it is missing, Spanish.
- **Cost.** Every locale doubles the production build time and image size of the web. This is accepted for two languages. A third language would justify moving to runtime translation.

### Authentication

- `auth-service` signs JWTs with HS256. The shared secret is configured only in `auth-service` and the three APIs (`management-api`, `shipments-api`, `public-api`). `mail-service`, `files-service` and `monitoring` have no HTTP and never see it.
- The token carries the user, the department and the permission codes, so an API authorises a request without calling `auth-service`.
- `auth-service` publishes `permissions.changed` and `user.disabled`. Each API keeps a short in-memory deny list and rejects tokens of affected users before they expire (access tokens last 15 minutes today).
- The token format and lifetimes do not change from the specification (Sessions and tokens).

### Customer registration and session handoff

The split preserves the existing HTTP contract. To a client, registration is complete when both the account and its customer record are ready. The browser can log in immediately after the `201` with `user_id`, `customer_id` and `email`.

- Auth reserves a pending account and stages a provisioning request in the same transaction. Management creates the customer record and stages an outcome in its transaction. Both messages are durable. The `user_id` correlates the request and outcome and makes repeated delivery of the request resolve to the same customer. A different user's existing tax ID is a conflict. The pending account cannot log in. A temporary timeout leaves it pending for a retry of the same registration rather than starting another request.
- Auth activates the account and stores the outcome before returning `201`. A rejection keeps the existing registration error semantics. Requests use the customer fields management needs and never carry a password or hash.
- Login and refresh use auth-owned account data. Auth applies customer status and collaborator and pickup-point access updates to a local projection keyed by user. The initial data must be loaded and caught up before switching traffic, so an existing customer can refresh and `/auth/me` keeps its current response during cutover.
- Auth publishes `user.disabled` and `permissions.changed` with `data.user_id`. The latter covers role changes, transfers between departments and reactivations. Consumers use the event ID and issuance ordering to invalidate older access tokens without letting duplicate or out-of-order events restore access. Management consumes the events for auditing.

### Events

- One JetStream stream `AMASON`, subjects `amason.<env>.<event>`, where `<env>` is `dev` or `prod`, so both environments cannot read each other's events if they ever share a broker.
- Each service has a durable consumer per subject it handles, with explicit acknowledgement, a retry limit and a dead-letter subject for messages that keep failing. Handlers must be idempotent: events carry a unique `id` and may arrive more than once.
- The envelope is the one in the specification (`id`, `type`, `actor`, `date`, `data`) and the types live in `domain::events`. The catalogue in the specification stays the single list of events and says who publishes and who consumes each one.
- **Transactional outbox in the existing `event` table.** A service inserts the event row in the same transaction as the change it reports, then a relay inside the same service publishes the row to NATS and marks it published. If the process dies between commit and publish, the relay publishes the row on restart, so no event is lost. The `event` table needs a `published_at` column (null until published) and a `source` column (the publishing service), added by the database team. The same table remains the business event log of ADR 0005.
- Vehicle positions are not business events (ADR 0003) and are not written to the event log. The simulator publishes `vehicle.position` on a core NATS subject without persistence (a lost position is replaced 5 seconds later). The driver PWA sends real positions to `shipments-api` over `/ws/positions`, which publishes them on the same subject. `shipments-api` consumes the subject and fans positions out on `/ws/tracking`. This changes the source side of ADR 0003: the simulator no longer opens a WebSocket or uses a token.

| Publisher | Events |
|---|---|
| `auth-service` | `user.created`, `user.disabled`, `permissions.changed`, `user.logged_in`, `user.login_failed` |
| `management-api` | `invoice.issued`, `document.uploaded`, `mail.send` |
| `simulator` | `vehicle.position` (core NATS, not persisted) |
| `shipments-api` | `vehicle.position` (from the driver PWA), `shipment.registered`, `shipment.status_changed`, `shipment.cancelled`, `shipment.delivered`, `route.confirmed`, `route.rescued`, `route.completed`, `route.cancelled`, `vehicle.broke_down` |
| `public-api` | `order.placed`, `payment.confirmed`, `mail.send` |
| `mail-service` | `mail.sent`, `mail.received` |
| `files-service` | `document.stored`, `document.deleted` |

| Consumer | Listens to |
|---|---|
| `management-api` | `user.*`, `permissions.changed` (audit log), `shipment.*` (audit and invoicing), `mail.received` (inbox view) |
| `shipments-api` | `vehicle.position`, `order.placed`, `payment.confirmed`, `permissions.changed`, `user.disabled` |
| `public-api` | `shipment.status_changed` (customer area), `permissions.changed`, `user.disabled` |
| `mail-service` | `mail.send`, `shipment.delivered`, `shipment.cancelled` (notification to the customer) |
| `files-service` | `document.uploaded`, `document.deleted` |
| `monitoring` | every event, for counters and alerts |
| `simulator` | `route.confirmed`, `route.rescued`, `route.completed`, `route.cancelled` |

### The simulator follows the real routes

Once routes exist (`shipments-api`), the simulator drives each simulated van along that van's real route, so it appears on the map as it would in production.

- **It does not read shipment tables** and has no database user. It learns the routes from events only.
- **`route.confirmed`** carries the route id, the vehicle id, the date, the ordered stops with their coordinates and, when available, the road geometry of the path (the OSRM response polyline). Without geometry the simulator joins the stops with straight segments. On this event the simulator starts moving that van.
- **`route.rescued`** changes the stops of the route and the van that serves it. **`route.completed`** and **`route.cancelled`** stop the van.
- **Durable consumer.** The simulator has a durable JetStream consumer on these events. After a restart it replays the day's routes that have not been completed or cancelled and puts each van back at the point of its path that matches the elapsed time.
- **Output.** It publishes `vehicle.position` along the path, as described above. Stop arrivals still reach `shipments-api` through the normal delivery flow, not through the simulator.
- **Until routes are implemented** it keeps its current behaviour, with the fixed routes of its configuration. The two modes are switched by a setting: with no `route.confirmed` for a van, it keeps driving its fixed route.
- **Consequence for `shipments-api`.** The event must carry everything the simulator needs, since it cannot query anything. `route.completed` and `route.cancelled` are added to the event catalogue of the specification.

### Events in both directions: pushing to the browser

NATS never reaches a browser. Each API that has a web client exposes one authenticated `/ws/notifications` per user. The API listens to the events that user may see and pushes a small message `{type, id}`. The web then fetches the detail over REST. When the socket reconnects, the web reloads what it shows, so a lost push does not leave stale data. Example: IMAP polling in `mail-service` stores a message and publishes `mail.received`; `management-api` pushes `{type: "mail.received", id}`; the inbox adds the message without a manual refresh. The return path (browser to service) is always a normal REST call.

### Database

- One external MariaDB, as today. **Each table is owned by exactly one service**, and only the owner writes it and runs its migrations.
- **Amendment (December 18):** the database team cannot create accounts, so every service connects with the single shared account. The ownership rule is enforced by the CI check and review, not by database grants. A service reads `AUTH_DATABASE_URL` only if one is set, otherwise `DATABASE_URL`.
- No cross-service joins. A service that needs data from another keeps a minimal local copy filled from events (for example `shipments-api` keeps the customer name and address from `order.placed` in the shipment, and `management-api` keeps no copy of users beyond an id and a display name).
- During shipment extraction, the owner events `customer.changed`, `user.profile_changed` and `collaborator.logistics_changed` populate the shipment directory read models. The monolith publishes the initial snapshots and changes until the corresponding owner services are extracted. Each projection records the last event ID to make replays safe.
- The shared table prefix logic stays in `domain` and every service uses it.
- **Cross-service foreign keys stay in the database** (there are 120 foreign keys). They protect integrity but do not let a service write or join another service's tables.
- **Reference tables** `province`, `rate` and `setting` are written by `management-api` and readable (`SELECT` only) by every service, because they are small, change rarely and are read by several services. `setting` changes also publish `settings.changed` so services refresh their copy.
- **The Android manual and texts are out of scope.** The tables `language`, `screen`, `text`, `text_translation`, `image`, `image_file`, `image_translation`, `manual_section` and `manual_block` belong to a separate Android app that reads texts and images from the database by another route. No service of this ADR owns or writes them. That app must use its own read-only database user limited to those tables.

### Mail

Gmail remains the real mail server over SMTP and IMAP (ADR 0007). `mail-service` is the only process with the Gmail credentials. It persists every message in the `message` table, which also fixes the inbox being lost on API restart. Running our own Postfix is rejected (see below).

### Routing and deployment

Caddy routes by path to each service (`/api/v1/auth`, `/api/v1/management`, `/api/v1/shipments`, `/api/v1/public/tracking`, `/api/v1/store`, `/api/v1/customer`, and the `/ws/*` paths). Each service is a crate with its own Dockerfile target, image and Compose container. `mail-service`, `files-service` and `monitoring` publish no port. The deploy script, image tags and the pull-based update do not change. The VM has 6 GB (Oracle) or 4 GB (GCP): each Rust service must stay small, and `monitoring` stays light.

## Alternatives considered

- **Modular monolith** (same boundaries, one process, in-process bus). Fastest and safest before 18 December, and the service boundaries would exist as modules. Rejected by the team because it does not deliver independent deployment, isolation of the mail and FTP side effects, or the broker the project wants to show. It stays the fallback if the migration order below slips.
- **A separate database or schema per service.** The strongest isolation, but the database team runs one database for both environments and we cannot create schemas freely. Table ownership plus per-service database users gives most of the benefit.
- **Asymmetric JWT (RS256 or EdDSA)** so only `auth-service` holds the signing key. It is more secure, since a compromised API could not forge tokens. The team accepts the weaker HS256 for now to avoid changing the token, the key distribution and the clients days before delivery. It can be changed later without touching the event design.
- **Our own mail server (Postfix and Dovecot).** There is no domain or MX record (we use DuckDNS), GCP blocks outbound port 25 and a new IP has no deliverability. Gmail is free and works.
- **Direct HTTP calls between services.** Simpler to debug, but it couples publishers to consumers and makes mail and FTP failures break the request that caused them.
- **Keep the in-process bus (ADR 0005).** It cannot cross processes.

## Consequences

- ADR 0005 is superseded by this ADR once accepted. Its rules for handlers (publisher does not know listeners, state is written by the request and the event only reports it) still hold. `domain::events` and the specification's catalogue stay.
- Mail, FTP and monitoring failures no longer affect the request that triggered them. A failed handler is retried and ends in a dead-letter subject.
- Delivery is at least once (outbox relay plus JetStream redelivery), so handlers must be idempotent, using the event `id`.
- More moving parts: seven containers instead of one, one NATS connection per service, and more memory on a small VM. Local development needs NATS in `docker-compose.yml`.
- ADR 0008 planned FTP control and passive ports open in the firewall. With the external FTP client dropped (it was only for testing), those ports (21 and 30000-30009) and their firewall rules must be closed, and the FTP server publishes no port. The FTPS certificate is then only used between `files-service` and the server, so its name must match the internal hostname (`DOCUMENT_FTP_TLS_NAME`) or use a private CA (`DOCUMENT_FTP_CA_FILE`).
- The simulator needs no token, so a leaked simulator token can no longer inject positions. Anyone who can reach NATS can still publish, so NATS must never be published outside the Compose network.
- Request tracing across services needs a correlation id carried in the event envelope. `monitoring` is the place to read it.
- Authorisation stays local to each API, but revoking a token takes effect only when the event arrives. Between the change and the event, a token is valid until it expires or the deny list is updated.
- HS256 means that anyone who gets the secret from any of the four services can issue tokens for every service.
- `docs/data-model.md` describes 47 tables and the database has 60. It must be brought up to date with the owner service of each table (see the annex) in the same work.
- Mail persistence needs a column for the address of an external sender: `message.sender_id` requires a user, and the PO decided that anyone may write from outside. The database team must add it before `mail-service` stores incoming mail.

## Risks

- **Deadline.** Splitting five days before delivery risks a working system turning into several half-working ones. Mitigation: the migration order below lets each step ship on its own, and the monolith keeps serving whatever has not moved.
- **Shared database.** One database server is a single point of failure and the table prefix migration (`DEV_` to `dev_`) is still pending. Services must not start until the prefix is configurable.
- **Small VM.** Seven containers plus Caddy, NATS and the web on 4 to 6 GB. Measure memory after the second service moves.
- **Outbox table is shared.** Every service inserts into `event`, the one exception to single ownership (see the annex). A bug in one service could write or mark another service's rows. Each service's relay filters by `source`.
- **Ownership drift.** Without review, a service will read another's tables. A grants check in CI (or a review rule in CODEOWNERS) is needed.

## Migration order

The team accepted the split for Sprint 3 and planned each step as an issue (#281 to #289). The modular monolith stays the fallback: if a step slips, what is done ships and the rest waits.

1. Add the NATS client and the event envelope to `domain`, publish and consume with a durable consumer in the current API, keeping the in-process bus as an adapter. No behaviour change.
2. Extract `mail-service` and `files-service` (they have no public HTTP and only react to `mail.send` and `document.uploaded`).
3. Extract `auth-service` and add `permissions.changed` and `user.disabled` handling to the API.
4. Extract `public-api` (store, cart, customer area, payments) and `shipments-api`, with `order.placed` linking them.
5. Rename the remaining API `management-api`, add `/ws/notifications`, then add `monitoring`.
6. The grants check in CI, once the services run (the per-service database users were dropped: there is a single account). The outbox (step 1) uses the existing `event` table.

Each step is its own issue with its own estimate, and the Compose file, Caddy routes and `docs/deployment.md` change in the same PR as the step that needs them.

## Annex: table ownership

The database has 60 tables and `product_translation` is the first new one (names without the `dev_` prefix, counts of 16 December 2026). Each table has one owner service, which writes it and runs its migrations. Other services get its data from events, with a minimal local copy when they need it.

| Owner | Tables |
|---|---|
| `auth-service` | `app_user`, `role`, `permission`, `role_permission`, `user_role`, `department` |
| `management-api` | `customer`, `supplier`, `product`, `delivery_note`, `invoice`, `document`, `folder`, `folder_permission`, `audit_log`, `setting`, `province`, `rate` |
| `shipments-api` | `shipment`, `shipment_status_history`, `delivery`, `pickup_point`, `pickup_point_hours`, `warehouse`, `warehouse_sector`, `vehicle`, `vehicle_model`, `vehicle_type`, `vehicle_assignment`, `vehicle_incident`, `vehicle_maintenance`, `vehicle_position`, `driver`, `driver_license`, `route`, `route_stop`, `alert`, `complaint` |
| `public-api` | `customer_order`, `order_line`, `payment`, `product_translation` (new), `collaborator`, `logistics_application`, `sales_agreement`, `sales_negotiation_step`, `seller_payout`, `commission` |
| `mail-service` | `message`, `message_recipient`, `message_attachment` |
| Shared outbox | `event` (every service inserts its own events; see Events) |
| Out of scope (Android app) | `language`, `screen`, `text`, `text_translation`, `image`, `image_file`, `image_translation`, `manual_section`, `manual_block` |

`files-service`, `monitoring` and `simulator` own no tables. `files-service` stores bytes on the FTPS server and `document` metadata stays in `management-api`.

Decisions behind the table:

- **Orders belong to `public-api`**, not to `management-api` as first drafted. The store must have an order number before it sends the customer to Redsys, and it records the payment when Redsys calls back. `management-api` receives `order.placed` and `payment.confirmed`, keeps a minimal copy for delivery notes and invoices, and publishes `invoice.issued`.
- **Customers belong to `management-api`.** The customer area of `public-api` reads and changes the customer through events (`customer.update_requested`, `customer.erasure_requested`) answered by `management-api`, which owns the GDPR export and deletion of that table. If the PO prefers the opposite, only these two commands move.
- **The marketplace tables** (`collaborator`, `logistics_application`, `sales_agreement`, `sales_negotiation_step`, `seller_payout`, `commission`) go to `public-api`, with the store. The logistics application approval is an event (`collaborator.approved`) that `shipments-api` listens to.
- **`product` stays in `management-api`.** `public-api` keeps a catalogue copy updated by `product.changed`.
- **`alert` and `complaint` belong to `shipments-api`**, because they come from shipment and fleet events. Other services that need to raise an alert publish an event.
- **`pickup_point` references `collaborator`** with an id only. The foreign key stays, but `shipments-api` never reads the collaborator table: it receives the data it needs with `collaborator.approved`.
