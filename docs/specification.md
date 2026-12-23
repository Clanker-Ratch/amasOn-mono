# Technical specification – amaSón management software

Version 4 · December 17, 2026 · Tore

## Cohesion fixes of December 17

The cohesion review of December 17 compared this document with [ADR 0009](adr/0009-event-driven-service-split.md), [`data-model.md`](data-model.md) and the code on `dev` ([#332](https://github.com/Clanker-Ratch/amasOn-mono/issues/332)). These changes remove the contradictions it found. Where the code is behind, the text says so and links the issue that closes the gap.

- **Architecture:** the December 18 delivery runs on the current API. The split into services of ADR 0009 is the target architecture, built after the delivery (see [Overall architecture](#overall-architecture)).
- **Repository:** the tree lists the crates and modules that exist today.
- **Data model:** the collaborator and marketplace tables are in the database, not a proposal. The tables and columns from the first model that are out of scope stay in the database but the product does not use them.
- **API:** the route table lists every route the API serves, and the audit log exports as CSV or PDF.
- **Permissions:** `shipments.manage` also guards the rates, the warehouse scan and the routes. `suppliers.manage` and `items.manage` are out of scope, and their routes go away ([#365](https://github.com/Clanker-Ratch/amasOn-mono/issues/365)).
- **Audit:** the API already lets only the administrator read the log; the web still shows the section to heads of department ([#366](https://github.com/Clanker-Ratch/amasOn-mono/issues/366)).
- **Quality:** two integration test files do not run in CI, and deploys do not wait for CI ([#367](https://github.com/Clanker-Ratch/amasOn-mono/issues/367)).

## Changes from the December 15 version

This version aligns the specification with the feature schema the PO approved on December 16, 2026: three blocks (Administration, Logistics and Marketplace) and a common base, all in one installable web app. The new [Functional scope](#functional-scope) section describes it.

- **One PWA for everyone:** the whole web is a PWA, installable on phones and desktops. The driver and the pickup point are views inside it, chosen by the account type, not a separate app.
- **Three blocks:** Administration (orders, delivery notes and invoices, sellers, marketplace supervision, seller payouts, reports, users, log), Logistics (shipments, routes, live map, drivers and pickup points) and Marketplace (store, shipments, customer account, collaborator applications and seller panel). There is no purchasing or sales department: accounting and selling (orders, sellers) live inside Administration (PO, December 17, 2026). The management menu has five entries, Home, Mail, Documents, Logistics and Administration, and each area shows its sections as tabs (issue 403).
- **No own items:** amaSón sells nothing of its own. Everything in the store comes from sellers, so supplier and item management, stock and the minimum-stock alert leave the scope.
- **Send a parcel:** a customer can quote, prepay and drop a parcel at a pickup point from the public web (see [Send a parcel](#send-a-parcel)).
- **Lighter logistics:** fleet maintenance and MOT, the daily vehicle assignment by driving licence, the "I'm stranded" button and the automatic rescue leave the scope. Vehicles are a simple list of available or not.
- **Simpler driver flow:** load check, start of the route, delivery by scanning the QR code and the urgent cancellation alert, which the PO confirmed on December 17. The PIN for high-value shipments leaves the scope (PO, December 17). Since December 21 the receiver also shows a DNI or NIE and signs on the screen, both at the door and at a pickup point, and the signature goes on a delivery note (PO, December 21, APP-03, see [Proof of delivery](#proof-of-delivery)).
- **Log:** the log records completed actions, processes started and abandoned, and failed procedures, of everyone except customers, and only the administrator reads it (the "super administrator" of the schema is the administrator, not a new role: PO, December 17).
- **Accounts:** browsing the store and tracking a shipment need no login, but buying in the store and sending a parcel need an account (PO, December 17). Customers and collaborators have an account for their own area, and one login sends each account to its view.

## Changes from the December 11 version

This version aligns the specification with what is already built on `dev` and with the decisions taken since December 11, and lists the client requirements that were missing, pending the Product Owner's approval.

- **Team roles:** Tore is the Product Owner and jgargal98 the Scrum Master.
- **Data model:** [`data-model.md`](data-model.md) describes the shared database as it is, after the database team normalised it. Table, column and state names are in English, and the table in [Data model](#data-model) uses them.
- **Table prefix:** the tables of `dev` carry the lowercase `dev_` prefix and the tables of `prod` have none, in the one shared database ([ADR 0007](adr/0007-environments-mail-and-documents.md)).
- **Errors:** the error body uses English keys, `{"code": "...", "message": "..."}` ([ADR 0004](adr/0004-api-error-format.md)).
- **Backend modules:** the folder and file names in the backend are in English (`mail/`, `documents`, `routes.rs`, `service.rs`...).
- **Mail:** every employee has their own mailbox on the project's mail server (Stalwart, [ADR 0011](adr/0011-own-mail-server.md)), and no message is kept in the database (PO, December 21, 2026). The mail the system writes (invoices) goes through the same server, or through the project's Gmail account where there is none ([ADR 0007](adr/0007-environments-mail-and-documents.md)). Mailpit captures those notices in local development.
- **Documents:** files are stored on an FTP server in the deployment, as the teacher requires ([ADR 0007](adr/0007-environments-mail-and-documents.md)). An environment without an FTP password keeps them on a local disk volume.
- **Deployment:** the `dev` environment runs on a Google Cloud VM with Docker Compose and Caddy at `dev.amas0n.me` ([ADR 0007](adr/0007-environments-mail-and-documents.md)). `prod` runs on a second Google Cloud VM with the same Compose ([`deployment.md`](deployment.md)). Oracle Cloud ([ADR 0006](adr/0006-deploy-on-oracle-cloud-always-free.md)) is not used for now.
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
| Web (all blocks)    | TypeScript + Angular, installable as a PWA               | A framework the team already knows, with built-in forms, routing and HTTP client      |
| Marketplace (public) | TypeScript + Angular (same app, public part)             | Shares components and the API client                                                  |
| Public tracking page | Plain HTML, CSS and JavaScript in `web/public/track/`     | No build step; it only reads `GET /api/v1/public/tracking/{code}`                     |
| Driver and pickup point views | Views of the same Angular PWA, chosen by account type | Browser GPS and camera for QR codes, with no second codebase                    |

The web apps could be written in Rust with Leptos or Yew (compiled to WebAssembly), but the ecosystem of components and maps is much smaller and brings no noticeable efficiency to users. [ADR 0002](adr/0002-record-the-application-stack.md) records why the driver app is a PWA and not a native Kotlin app.

## Overall architecture

**For the December 18 delivery**, one Rust API (`crates/api`) holds the logic, the permissions and the database access. Every other part only talks to it:

- The web, one Angular PWA for every user, split into the blocks of [Functional scope](#functional-scope):
  - Administration and Logistics: REST and the tracking WebSocket.
  - Marketplace (public): REST for the store, tracking without an account, sending a parcel, pickup points, the customer account, collaborator applications and the seller panel.
  - Driver and pickup point views: REST for the route, deliveries and parcels at the point; the driver view also uses the WebSocket to send positions and receive alerts.
- Van simulator: sends positions through the same WebSocket as the app.
- MariaDB database on a shared server, built by the database team; only the backend connects to it.
- External services: the project's mail server for every employee's mailbox (IMAP, SMTP and its HTTPS API) and Resend to deliver to other domains, the project's Gmail account for system notices where there is no mail server (Mailpit in local development), an FTP server for documents, Redsys in sandbox, OSRM for route times and OpenStreetMap tiles for the maps.

**Target architecture.** [ADR 0009](adr/0009-event-driven-service-split.md) splits the API into services connected by events over NATS JetStream. It is built after the delivery, one service at a time, so nothing in the demo depends on it. Until a service is extracted, its routes stay in the API with the paths of [REST API and WebSockets](#rest-api-and-websockets) (ADR 0009 groups them later under `/api/v1/management`, `/api/v1/store` and `/api/v1/customer`), and the simulator keeps sending positions to `/ws/positions` with its token.

| Service (ADR 0009) | State on `dev` | Issue |
|---|---|---|
| `auth-service` | Inside the API | [#283](https://github.com/Clanker-Ratch/amasOn-mono/issues/283) |
| `shipments-api` | Inside the API | [#284](https://github.com/Clanker-Ratch/amasOn-mono/issues/284) |
| `public-api` | Inside the API | [#285](https://github.com/Clanker-Ratch/amasOn-mono/issues/285) |
| `management-api` | The rest of the API | [#286](https://github.com/Clanker-Ratch/amasOn-mono/issues/286) |
| `mail-service` | Crate and container exist; the container validates its settings and waits. The API calls the mail library in process | [#281](https://github.com/Clanker-Ratch/amasOn-mono/issues/281) |
| `files-service` | Crate and container exist; the container validates its settings and waits. The API calls the storage library in process | [#281](https://github.com/Clanker-Ratch/amasOn-mono/issues/281) |
| NATS client, event envelope and outbox | Available in the current API with a durable alert consumer; the in-process adapter is the default | [#281](https://github.com/Clanker-Ratch/amasOn-mono/issues/281) |
| `monitoring` | Not built | [#286](https://github.com/Clanker-Ratch/amasOn-mono/issues/286) |
| A database user per service | Done: script `0011` and its check in CI | [#287](https://github.com/Clanker-Ratch/amasOn-mono/issues/287) (closed) |

Where ADR 0009 names parts that the PO took out of scope on December 16 (suppliers, items, daily assignment, rescue and fleet), [Functional scope](#functional-scope) wins: no service owns them.

## Functional scope

The web is made of three blocks, Administration, Logistics and Marketplace, on a common base. The whole web is one PWA: it installs on phones and desktops, and each account sees what its type allows. The PO approved this scope on December 16, 2026.

### Administration

Runs the company. The administrator sees and can do everything (see [Security, permissions and audit](#security-permissions-and-audit)).

| Section | What it does |
|---|---|
| Users and permissions | List users in three tabs, System (employees, administrators and service accounts), Collaborators (outside drivers, pickup points and sellers, with their services) and Customers (accounts that are only customers), with filters; create and edit a user, permissions per department, activate or deactivate an account. A head of department sees only the employees of their department, without tabs (PO, December 20, 2026) |
| Sellers | Pending applications (validate or reject), negotiation of the agreement (proposals, commission, payout day, signed contract), list of sellers with the status of their agreement, suspend or terminate an agreement |
| Marketplace supervision | Published products (search, and see them by seller), withdraw a product, withdraw a collaborator's permissions |
| Seller payouts | Pending payouts per seller (sales, commission and net amount, sale minus commission), mark a payout as paid with its bank transfer reference, payout history with filters by seller and date |
| Delivery notes and invoices | New delivery note and invoice (PDF and CSV), listed in Documents |
| Orders | Place a manual order for a customer who calls or writes (PED-03): choose the customer and the products, and send it. The latest orders are listed below |
| Orders report | History of orders with their amounts, filtered by customer and by order date, with the totals (cancelled and returned orders are listed but not added), and export of the result to CSV (INF-04, a *could* item that the PO is asked to approve in this PR) |
| Log (administrator only) | Completed actions, processes started and abandoned, failed procedures, filters by person, block and date, export to PDF. It records everyone except customers |

**Manual orders (PED-03).** A customer calls or writes to ask for products, and an employee with `orders.manage` (administration) places the order for them. Sending it does everything in one step (PO, December 17, 2026):

- The order is registered with an automatic number (`M-` and 16 characters), the channel (phone or email) and the employee who handled it. Its products are the ones on sale in the store, so each marketplace line counts for its seller as any other sale, and is owed to the seller once the order is delivered.
- Its shipment goes to logistics at once, from the first active warehouse to the customer's address, as a store order's shipment. The order moves straight to `in_logistics` and its shipment to `paid`, so the warehouse can receive it (#590): the customer pays the invoice by their billing mode, not through Redsys.
- Its invoice takes the next number of the invoice series (see Orders and billing) and lists the products with their own VAT and the shipping as one more line with 21% VAT. It is due on the order date, or on the customer's billing day for `fixed_date` customers. The PDF and CSV are kept in the "Invoices" folder of Documents. Placing the order is enough to issue it: it does not need `billing.issue`.
- The invoice is emailed to the customer's address with the PDF attached, even if the customer is not a collaborator, because the system sends it and not an employee. Replies go to the employee. If the customer has no email or the mail fails, the order stays placed and the page says so, so the employee can send the invoice by hand.

**Points and progress of an order (#554).** An order can have an origin and a destination pickup point, two different active ones. The origin gives the sender's address and the destination the delivery address and the shipment's `point_number`; without them the order goes from the warehouse to the customer's address. They can change while the order is `registered` and its shipment has not started.

The API writes these order states:

| State | When |
|---|---|
| `registered` | The order is created |
| `in_logistics` | A manual order is placed or the store payment is confirmed |
| `shipped` | All its parcels have reached the warehouse |
| `out_for_delivery` | All its parcels are out for delivery, at a pickup point or delivered |
| `delivered` | All its parcels are delivered |
| `cancelled` | The order is cancelled |

Returns do not count as parcels of the order. `returned`, `in_preparation`, `prepared`, `received` and `problem` are only accepted as filters of `GET /orders`: nothing in the API writes them. The counters of each pickup point come from `v_pickup_point_counters`: an order counts as picked up at its origin from `shipped`, and as delivered at its destination from `delivered`.

### Logistics

The system proposes and the manager confirms.

| Section | What it does |
|---|---|
| Shipments | List filtered by status, shipment detail (status history and where it is), mark a manual shipment as paid, receive it in the warehouse, flag an incident or cancel it, prepaid shipments waiting to reach the pickup point |
| Routes | Warehouse scan (QR code, receive a paid parcel, proposed vehicle, accept or change it), today's routes (stops in order, confirm), vehicles (a list: available or not) |
| Live map | Map with every driver, deviation alerts, urgent cancellations received |
| Drivers and pickup points | Drivers (own and collaborators), pickup points (address, opening hours, capacity), pending applications (approve or reject, with the location of a pickup point), revoke a collaborator. Each pickup point is listed once: an approved collaborator's point is revoked from its row in the pickup point list |

**Driver and pickup point views.** Inside the same PWA, the account type decides which view opens.

- **Driver view:** load check (scan every QR code at the start of the day), today's route (start it on leaving, stops and map), delivery (at the address, scanning the QR code, then the receiver's DNI or NIE and signature) and urgent cancellation (a full-screen alert with a sound when one of its parcels is cancelled, and that QR code is blocked).
- **Pickup point view:** parcels waiting to be collected (a list), hand over a parcel (scanning its QR code, then the receiver's DNI or NIE and signature) and receive a prepaid shipment (check weight and volume, recalculate the price if they do not match, put the label on).

#### Proof of delivery

When a parcel is handed to its receiver, by the driver at the address or by a pickup point, the receiver types a DNI or NIE and signs on the screen (PO, December 21, 2026, APP-03). The receiver is not asked for a name. A driver who leaves a parcel at a pickup point or collects a return does not ask for one.

- The app sends `receipt`: `id_number` and `signature`, a JPEG data URL (`data:image/jpeg;base64,...`, at most 200 KB) drawn on a white background. The app and the API check the DNI or NIE letter; a wrong one answers 422 `INVALID_ID_NUMBER` and the stop stays open. A missing or unreadable signature answers 400.
- In the same transaction as the move to `delivered`, the API writes the `delivery` row (driver or pickup point, the ID, and the signature file's key in `signature_path`), the audit entry and a delivery note numbered with the tracking code, `Delivery note <tracking code>`, as PDF and CSV in the shared "Delivery notes" folder of Documents. The PDF shows the parcel, the recipient's address, the order number if there is one, the pickup point if it handed the parcel over, and in the "Received by" box the ID, the Madrid date and time and the signature.
- This delivery note is a document, not a `delivery_note` row: that table needs an order and only one per order, so the delivery note of an order is still issued by hand (PED-01).
- A retry after a lost answer writes nothing again.

### Marketplace

The public web. amaSón has no items of its own: collaborators sell everything (see [Marketplace and collaborators](#marketplace-and-collaborators)).

| Section | What it does |
|---|---|
| Store | Home with the shipping services (track a shipment, send a parcel, become a collaborator) and the featured products, or the latest ones when none is featured; catalogue (search and categories), product page and cart without login; payment with Redsys needs an account |
| Shipments | Tracking with the tracking code (no login), send a parcel with an account (parcel details, quote, prepayment and pickup point), receipt with the code to take to the point |
| My account | My orders, my shipments, my details and addresses |
| Legal pages | Legal notice, privacy and cookies, linked from the store footer (no login) |
| Become a collaborator | Apply to be a seller, a driver or a pickup point, and see the status of my applications |
| Seller panel | My products (publish and edit), my sales, my payouts, my agreement |

Without an account a visitor can only browse the store and track a shipment with its code. Paying for an order and sending a parcel need an account (PO, December 17, 2026, replacing the guest checkout decided earlier that day).

### Common base

- **One PWA:** the whole web installs on phones and desktops, one app for everyone.
- **Single login:** it sends each account to its view by role. Browsing the store and tracking a shipment do not need it; buying and sending a parcel do.
- **Internal and external mail:** inbox, sent, compose and reply.
- **Documents:** folders per department, upload and download files.
- **Notifications:** a bell with the alerts of the user's role.
- **Help** (`/help`, #509): frequently asked questions for everyone, and an incident ticket for any logged-in account (customer, collaborator or employee) with a message and up to 5 attached files of 10 MiB each. Each ticket gets the next number (1, 2, 3...) and becomes a folder named after it inside "Claims", a shared folder of the Administration department in Documents, with the files and a CSV (`ticket;created_at;user;message`, Madrid time, the user's email). The folder is the whole record, with no table of its own: the number is the highest numbered folder in "Claims" plus one, trashed ones included (PO, December 20, 2026). "Claims" is created on the first ticket with an edit grant for Administration; the person who opens a ticket gets no access to Documents.
- **Daily dashboard:** the home page of the management web shows what happened today and what is left to do, with only the parts of the sections the employee can open. Shipments (with `shipments.manage`): how many were registered, delivered or had an incident today, from the status history. Invoices (with `billing.issue`): how many were issued today and their total, voided ones left out, and how many are overdue. Pending tasks, each with its count and a link to its section: unread alerts (everyone), collaborator applications to review (`logistics.collaborators.approve`), seller agreements in negotiation (`marketplace.agreements.manage`) and sellers waiting for a payout (`payouts.manage`). "Today" is the Madrid calendar day.

### How the blocks connect

| From | To | What happens |
|---|---|---|
| Marketplace | Logistics | Each order creates a shipment through the API |
| Administration | Logistics | A manual order creates its shipment and its invoice, which is emailed to the customer |
| Send a parcel | Pickup point | The customer drops the prepaid parcel |
| Logistics | Driver (and back) | Routes and alerts go down, positions come up |
| Become a collaborator | Logistics | Logistics approves drivers and pickup points; a pickup point is not approved without knowing where it will be |
| Become a collaborator | Administration | Administration validates sellers and negotiates with them |
| Administrator | All three blocks | Supervises them through the log: actions, abandoned processes and errors |

### Send a parcel

The way in and the way out of a parcel are chosen apart (#588):

- **In:** the driver collects it at the sender's address (`collect_at_sender`), or the sender leaves it at a drop-off point (`drop_off_point_id`).
- **Out:** it is delivered to the recipient's address, or to a delivery point (`delivery_point_id`). It is never routed back to its drop-off point.

`POST /shipments`, `POST /shipments/prepaid` and `POST /account/shipments` take these fields, plus `sender_postal_code` and `sender_city`, which are required to collect at home. Asking for collection and a drop-off point at once answers 400, and a point that does not exist or is not active answers 422 `PICKUP_POINT_UNAVAILABLE`. A prepaid shipment needs one of the two ways in. `recipient_address`, `recipient_postal_code` and `recipient_city` are always required; with a delivery point the web sends the point's own.

`GET /shipments/{id}` and the prepaid receipt return `collect_at_sender`, `sender_postal_code`, `sender_city`, `drop_off_point` and `pickup_point`, which is the delivery point (null when there is none). The receipt also returns `sender_address`. A paid parcel waiting for its sender to drop it shows `awaiting_drop_off`; one waiting to be collected shows `paid`.

1. **Parcel details** (Marketplace, logged-in customer): weight, size, origin and destination.
2. **Quote** (Marketplace): the price is calculated by weight and volume with the rates.
3. **Prepayment** (Marketplace): the customer chooses the way in and out, pays with Redsys, and gets a receipt with the code.
4. **Into the network:** the drop-off point checks weight and volume and puts the label on, or a driver collects the parcel at home. The warehouse scan receives a collected parcel.
5. **Delivery** (Logistics and driver): the parcel enters the routes like any other shipment and is followed with its tracking code.

**Number per pickup point (#534, pending PO approval).** Besides its tracking code, a shipment handed to a pickup point has a `point_number`: 1, 2, 3... at each point, independent between points, given when a delivery point is chosen and returned by `POST /shipments/prepaid` and `GET /shipments/{id}`, which also gives the point's `code`. The tracking code stays the global public code. Shipments without a delivery point have no number.

If the weight or the volume at the point does not match the quote, the real price is calculated, and the shipment goes on only if the customer agrees to it (PO, December 16, 2026).

### Shipments from a company's systems

A customer of type `company` registers its shipments through the API with its own account, without the web (#591). Anyone can sign up as a company, so administration approves each one first (#602, PO, December 22, 2026). [company-shipments-api.md](company-shipments-api.md) has an example.

- **Request:** `POST /account/shipments` takes the parcel, the sender, the recipient and the collection and delivery fields of `POST /shipments`, without `customer_id`: the shipment always belongs to the caller, and a request that names a customer gets 400.
- **Payment:** there is no Redsys payment. The shipment goes from `registered` to `paid` in the same request, with the comment "Billed by invoice" in its status history, and administration invoices it by the customer's billing mode. The API does not issue the invoice.
- **Answer:** 201 with `tracking_code`, `status` and `amount_cents`, the price of the rate without VAT.
- **Label:** `GET /account/shipments/{code}/label` returns the label only to the company that owns the shipment; for any other company it answers 404.
- **Approval:** `billing_approved` of the customer, `false` for every new one. An employee with `customers.manage` changes it with `PATCH /customers/{id}` or in the Customers page, which *Users › Customers* links to. A company that becomes an individual loses it.
- **Access:** companies not approved, individuals, deactivated customers and the other kinds of account get 403.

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
| Outgoing email        | lettre                                | SMTP submission from each employee's mailbox, and system notices                    |
| Mailboxes             | async-imap, reqwest                   | Reading each employee's mailbox over IMAP; creating it with the server's JMAP API   |
| QR codes              | qrcode                                | QR code of each shipment as SVG or PNG                                              |
| Redsys payments       | hmac, sha2, des, base64               | HMAC-SHA256 signature of the requests to the virtual POS                            |
| Geometry              | geo                                   | Distance to the route for the deviation alarm                                       |
| API documentation     | utoipa + utoipa-swagger-ui            | OpenAPI generated from the code, used by the web and the app                        |
| Configuration         | dotenvy                               | Environment variables per environment                                               |

On the web client: Angular with its router and HTTP client, Leaflet with OpenStreetMap for maps, and a TypeScript client generated from the OpenAPI. For the driver PWA: Angular's service worker and web app manifest to install it, the browser's Geolocation API for GPS, and the camera through `getUserMedia` with a QR decoding library.

Shared tools: Git and GitHub (backlog and PRs), Docker Compose for local services and for the deployed environments, `cargo fmt` and `cargo clippy` required before every PR, GitHub Actions to build and run tests.

## Repository and backend structure

A single repository (monorepo) with a Cargo workspace for everything in Rust and one folder for the Angular application, which serves every client. This way the simulator and the API share the same types and nobody copies structs by hand.

```text
amason/
├── Cargo.toml              # workspace
├── docker-compose.yml      # local services: mailpit (the database is on a shared MariaDB server)
├── crates/
│   ├── domain/             # shared types: events, mail, tracking, routing, geometry, dates
│   ├── api/                # Axum server: every public route today
│   │   └── src/
│   │       ├── main.rs     # start-up, config, router
│   │       ├── error.rs    # AppError → HTTP response
│   │       ├── tables.rs   # `sql`: writes the table prefix into every query
│   │       ├── events/     # in-process event bus and event recorder
│   │       ├── auth/       # user, customer and permission extractors (login.rs, jwt.rs, credentials.rs, registration.rs beside it)
│   │       ├── users/      # users and roles
│   │       ├── audit.rs, audit/ # audit log, process entries and PDF export
│   │       ├── alerts.rs   # role alerts written from domain events
│   │       ├── dashboard.rs # daily dashboard of the management web
│   │       ├── mail/       # internal and external mail, attachments
│   │       ├── documents.rs, documents/ # folders, documents and their permissions, delivery notes and invoices
│   │       ├── pdf.rs      # PDF drawing shared by billing and the log export
│   │       ├── master_data.rs, master_data/ # customers, vehicles and pickup points
│   │       ├── orders.rs   # orders and their lines
│   │       ├── shipments.rs, shipments/ # shipments, status, returns, prepaid, warehouse, driver route, pickup point, public tracking
│   │       ├── routing.rs  # route proposal, confirmation and estimated times
│   │       ├── payments.rs, payments/ # payments and Redsys
│   │       ├── store.rs    # public store catalogue
│   │       ├── applications.rs # collaborator applications
│   │       ├── marketplace/, marketplace_supervision.rs # agreements, seller products, payouts and supervision
│   │       └── tracking/   # positions, deviation and WebSockets
│   ├── mail-service/       # SMTP and IMAP library used by the API; its own binary waits for NATS (ADR 0009)
│   ├── files-service/      # document storage library (disk or FTPS) used by the API; its own binary waits for NATS (ADR 0009)
│   └── simulator/          # binary that moves fake vans
├── web/                    # Angular PWA: management web, public web (store, send a parcel, account), driver and pickup point views
│   └── public/track/       # public tracking page: plain HTML, CSS and JS, no build
└── infra/                  # deployment: Compose and Caddy (deploy/), Google Cloud (gcp/), Oracle, not used for now (terraform/)
```

Every backend module follows the same four layers, in separate files:

1.  `routes.rs`: declares the module's endpoints and the permission each one requires.
2.  `handlers.rs`: reads the request, calls the service and returns JSON. No business logic.
3.  `service.rs`: business rules (for example, that an invoice groups delivery notes from the same customer) and writes to the audit log.
4.  `repo.rs`: SQLx queries. It is the only place that touches the database.

Small modules that do not need the four layers yet (`audit.rs`, `documents.rs`, `routing.rs`, `orders.rs`...) live in one file, with a folder of helpers beside it when they need one, until they grow. The `mail/` module is the reference for the four layers.

The shared Axum state (`AppState`) holds the connection pool, the configuration, a `tokio::sync::broadcast` channel for real-time tracking and the domain event bus (see [Domain events](#domain-events)). The rest of the modules are created when their sprint arrives.

## Data model

The database is described in [`data-model.md`](data-model.md): 63 tables and 17 views, InnoDB and `utf8mb4`. That file is the source of truth for tables and columns; this section only summarises it. It runs on the shared MariaDB server, and one database serves both `dev` and `prod`. Table, column and state names are in English. Most primary keys are auto-increment integers. Dates with a time are `DATETIME`, and the tables that need them have `created_at` and `updated_at`. Data that other data gives is not stored: a view (`v_shipment`, `v_invoice`…) exposes it. Soft delete (`active = 0`) is used instead of deleting rows in the tables that have the column, so no history is lost. Amounts are stored in cents (`INT`, columns ending in `_cents`) to avoid rounding errors. Coordinates are stored as latitude and longitude (`DECIMAL(9,6)`), and distances are calculated in the backend.

**Table prefix.** Both environments share one database, so the tables of each environment need a different name: the tables of `dev` carry the lowercase `dev_` prefix (`dev_shipment`) and the tables of `prod` have no prefix (`shipment`) ([ADR 0007](adr/0007-environments-mail-and-documents.md)). The API takes the prefix from `DB_TABLE_PREFIX` (`dev_` in `dev`, empty in `prod`) and does not start if it is missing.

What the database team must deliver: the tables loaded on the shared MariaDB server, made-up test data, and one database account, shared by every service and both environments (the team cannot create more). The database cannot limit that account on the audit log, so the application only inserts into it by code and review.

| Area | Table | Key fields | Relationship |
|---|---|---|---|
| Users and permissions | `department` | name, description | 1–N users; the head is a user with `is_department_head` |
| | `app_user` | corporate email, password hash, name, last name, phone, type (`admin`, `employee`, `collaborator`, `customer`, `service`), department head or not (`is_department_head`), active, failed login attempts, locked until | belongs to a department (if an employee) |
| | `role` | name, department, created by | created by the administrator |
| | `permission` | code (see the [permission catalogue](#permission-catalogue)), department | role N–N permission (`role_permission`); user N–N role (`user_role`, with who assigned it) |
| | `audit_log` | user, action, target table and record, IP, date, old and new data (JSON) | inserts only, never modified |
| | `event` | type, data (JSON), actor, date; outbox columns for ADR 0009 (script 0004) | Store checkout records `payment.confirmed`; the general relay is tracked in [#281](https://github.com/Clanker-Ratch/amasOn-mono/issues/281) |
| | `setting` | key, value | thresholds, default terms, opening hours |
| Mail | `message` | Not used since December 21, 2026: mail lives in each employee's mailbox on the mail server. Old messages only | N recipients (`message_recipient`) and N attachments (`message_attachment`), also unused |
| Documents | `folder` / `document` | name, file path, size, MIME type, owner | hierarchical folders; permissions per folder and role (`folder_permission`: view, edit, owner), which a document can replace with its own (`document_permission`) |
| Master data | `customer` | tax ID, name, type (`individual`, `company`), payment mode (`immediate`, `fixed_date`), payment day, max. instalments (1–3), postal code, coordinates; province in `v_customer` | 1–N orders and shipments |
| | `supplier` | tax ID, name, contact | not used by the product: amaSón has no suppliers of its own |
| | `product` | reference, name, description, price, VAT, weight, seller (`collaborator_id`), active; names and descriptions per language in `product_translation` | published by a marketplace seller; supplier, stock, minimum stock and own product are not used by the product |
| Sales and billing | `customer_order` | number, customer, date, channel, status; net amount, taxes and total in `v_customer_order` | N lines (`order_line`: product, quantity, price, VAT) |
| | `delivery_note` | number, delivery date | 1–1 with an order; optional: the invoice that groups it |
| | `invoice` | number, issue and due dates, total, instalments, voided; status (`pending`, `paid`, `overdue`, `voided`) in `v_invoice` | groups N delivery notes from one customer |
| | `payment` | amount, method (`cash`, `card`, `redsys`, `bank_transfer`), instalment number, status, Redsys reference | of an invoice, a shipment or a store order |
| Shipments | `rate` | type (`letter`, `parcel`), max. weight and size, price | configured from administration |
| | `pickup_point` | name, address, location, own or external, commission %, active | created by the super admin; opening hours in `pickup_point_hours`, commissions in `commission` |
| | `warehouse` / `warehouse_sector` | name, address, location / code, capacity in parcels | a warehouse has N sectors; a sector holds N shipments |
| | `shipment` | tracking code, QR, customer, sender, recipient, weight, size, amount to collect, declared value, PIN hash (if high value), warehouse sector, number inside its pickup point (`point_number`); status and estimated arrival in `v_shipment` | optional: order; return → `original_shipment_id`. The PIN hash is not used: scanning the QR code closes the delivery |
| | `shipment_status_history` | status, date, user, location, comment | N per shipment (full history) |
| | `complaint` | customer, shipment or order, channel, description, status | customer claims |
| Fleet | `vehicle` | plate, type (`motorbike`, `van`, `truck`), max. load and volume, mileage, MOT (`inspection_date`) and next service, status (`active`, `broken_down`, `in_workshop`, `decommissioned`) | make and model in `vehicle_model`, required licence in `vehicle_type`; all in `v_vehicle`. The product only uses the plate, the load, the volume and whether it is available |
| | `driver` | user, available | licences (A, B, C) in `driver_license`; N vehicle assignments |
| | `vehicle_assignment` | vehicle, driver, date, origin (`automatic`, `manual`, `rescue`), status (`proposed`, `confirmed`, `cancelled`) | history of who drives each vehicle each day. Routes hang from it; the system fills it every day by licence (#526), rescue is not used |
| | `vehicle_maintenance` | type (`service`, `inspection` for the MOT, `repair`), workshop, dates, mileage, cost, invoice (document), status | of a vehicle, or of the incident that caused it. Not used by the product |
| | `vehicle_incident` | type (`breakdown`, `flat_tire`, `accident`, `out_of_fuel`, `other`), origin (`app_button`, `automatic_detection`, `manager`), location, status (`open`, `rescue_in_progress`, `resolved`) | of a route, or of a vehicle without one; rescue route. Vehicle and driver in `v_vehicle_incident`. Not used by the product |
| Routes and delivery | `route` | status (`proposed`, `confirmed`, `in_progress`, `closed`), deviation threshold in metres, trace | of a vehicle assignment, which gives its date, vehicle and driver (`v_route`); N stops |
| | `route_stop` | order, type, shipment or pickup point, estimated and actual time, status, original route if reassigned | of a route |
| | `vehicle_position` | route or vehicle, location, speed, simulated or not, date | many per route; purged after 30 days |
| | `delivery` | shipment, driver, signature (image path), ID number and whether it is valid, PIN verified, location, date | 1–1 with a delivered shipment, written when the receiver signs (APP-03). The receiver is not asked for a name, so `receiver_name` keeps the shipment's recipient; `pin_verified` stays empty. The time and place stay in the `delivered` row of `shipment_status_history` |
| Alerts | `alert` | type (low stock, unpaid, deviation, invalid ID, cancellation in delivery, breakdown, stopped vehicle, upcoming maintenance…), target, message, read | addressed to a department or a user. The product writes deviation, cancellation in delivery and new collaborator application alerts; the other types are not used |
| Marketplace | `collaborator` | individual or company, tax ID, legal and trade name, contact, address, IBAN, active | one user account (`user_id`); N applications, agreements, products and payouts |
| | `logistics_application` | collaborator, service (`driver`, `pickup_point`), status, reviewer, date, reason | reviewed by logistics |
| | `sales_agreement` / `sales_negotiation_step` | status, signed contract, who negotiated it / each proposal: commission, payout day, start date | negotiated by administration; the accepted proposal is in force |
| | `seller_payout` | seller, date paid, transfer reference, who recorded it; amounts in `v_seller_payout` | groups the order lines paid to a seller |

**Gaps in the database (to decide with the database team).**

- `app_user` has no column to invalidate the tokens of one user (`token_version`), which logout everywhere and password changes would need (see [Requirements pending PO approval](#requirements-pending-po-approval)).

**Tables the product does not use.** The database keeps tables and columns from the first model that are now out of scope: suppliers, stock, fleet maintenance, vehicle incidents and rescue, and the PIN at delivery. They stay as they are (the database team owns them), but the product does not read or write them. The nine tables of the Android app (`language`, `screen`, `text`...) are not used either ([#154](https://github.com/Clanker-Ratch/amasOn-mono/issues/154)).

Shipment states, as in the database: `registered → paid → in_warehouse → assigned → out_for_delivery → delivered`, with exits to `at_pickup_point`, `cancelled` and `incident`. A return is a new shipment with its own QR code and a reference to the original one.

A shipment gets to `paid` in one of these ways (#590): the confirmed Redsys payment of a prepaid shipment or of its store order, the registration of a manual order (billed by invoice), or logistics marking a manual shipment as paid in its detail page. The web does not offer that last one for a prepaid shipment, nor for the shipment of an order that is not in logistics yet. The first warehouse scan of a `paid` parcel moves it to `in_warehouse`.

## REST API and WebSockets

The API is REST with JSON under `/api/v1`, documented with OpenAPI at `/api/docs`. Every route requires a token except login, public tracking, active pickup points, the store catalogue and the Redsys notification. Errors follow one format: `{"code": "PERMISSION_DENIED", "message": "…"}` ([ADR 0004](adr/0004-api-error-format.md)) with the matching HTTP status code (400, 401, 403, 404, 409, 422, 500). A request without a valid access token gets 401, and a valid token without the permission the route needs gets 403. How tokens are issued and renewed is in [Sessions and tokens](#sessions-and-tokens).

### Date format

Every date and time sent through the API and the WebSockets is ISO 8601 text with seconds precision and the Madrid UTC offset (Europe/Madrid zone): `2026-12-11T11:46:00+01:00` in winter and `+02:00` in summer. The backend always accepts and returns this format, and the database stores them as `DATETIME` in UTC.

| Method and route                                                                                                          | Use                                                                        | Permission                  |
|---------------------------------------------------------------------------------------------------------------------------|----------------------------------------------------------------------------|-----------------------------|
| POST /auth/login · POST /auth/refresh · POST /auth/logout                                                                 | Log in with the corporate email, renew the access token, log out           | public                      |
| POST /auth/register | A customer creates their account and customer record, to buy and send parcels | public |
| GET /auth/me · POST /auth/password                                                                                        | The logged-in user with their permissions; change their own password       | employee                    |
| GET/POST/PATCH /users, /roles, /permissions · GET /departments                                                            | Manual management of users and permissions                                 | admin or head of department |
| GET /access-rules?role= or ?user= | The file and mail rules of a role or an employee: their mailbox (a role lists its members' mailboxes), and every folder and file grant stored for them with its level and source (`role`, `user`, `department`, `company`, or `drive` for the owner of a private drive). Grants are listed as stored, not inherited per subfolder | administrator |
| GET /audit-log?user=&entity=&from=&before= · GET /audit-log/export?format=csv\|pdf | Log; the same filters exported as one CSV or PDF file (up to 5,000 entries) | administrator |
| *Written by the API itself* | A wrong password of a known account is `login_failed`, and a logout is `update` on entity `session` with `{"event":"logout"}` in `data_after` (the `action` enum has no logout value). A sent mail is `create` and an opened message `read`, both on entity `message`. A wrong password for an unknown email has no user and is not written (#540) | administrator reads it |
| POST /audit-log/processes | The web reports a process started, abandoned or failed (`outcome`, `block`, `process`, `detail`), written to the log | employee |
| GET/POST /messages (JSON or multipart) · GET /messages/{id} · GET /messages/{id}/attachments/{attachment_id}            | Inbox and sending of internal and external mail, with attachments          | employee                    |
| DELETE /messages/{id} | Deletes the message from the caller's own mailbox (inbox or Sent) for good; another mailbox's id gets 404. Audited as `delete` of `message` with sender, recipients and subject, never the body | employee |
| GET/POST /mail/allowlist · DELETE /mail/allowlist/{entry} | The outside domains and addresses mail may be exchanged with (#552) | administrator |
| POST /internal/mail-hook | The mail server's allowlist check for each recipient (#552) | mail server (`MAIL_HOOK_SECRET`) |
| GET/POST /folders · PATCH/DELETE /folders/{id} · PATCH /folders/{id}/move · PUT /folders/{id}/permissions/{role_id} · GET /folders/{id}/documents              | Folder management and the documents of a folder. `PATCH /folders/{id}` renames a folder with `{"name":"…"}` | folder permissions and ownership |
| POST /documents (multipart) · GET /documents/{id}/download · PATCH /documents/{id}/move · PATCH/DELETE /documents/{id}          | Document management. `PATCH /documents/{id}` renames a document with `{"name":"…"}` | file permissions and ownership       |
| POST /help/tickets (multipart: `message`, up to 5 `files`) | Opens an incident ticket (see Help in [Common base](#common-base)) and returns `201` with `number`, `created_at` and `attachments`. `400` without a message, with more than 5000 characters or more than 5 files | any logged-in account |
| GET/PUT /documents/{id}/permissions                                                                                       | Permissions of a single document                                           | administrator or head of the department |
| GET/PUT /folders/{id}/grants · GET/PUT /documents/{id}/grants · GET /documents/people?q= · GET /documents/departments      | Who can open a folder or a document: roles, one person, a department or the whole company; people and department search | edit access to the folder or document (shared drives: administrator or head of the department) |
| GET /documents/shared · GET /trash · POST /trash/folders/{id}/restore · POST /trash/documents/{id}/restore                  | Files shared with me on their own; the trash and restoring from it                                          | any employee, on their own items |
| CRUD /customers, /vehicles, /pickup-points, /warehouses                                                                       | Master data; a vehicle is only available or not and belongs to a base (`warehouse`). A pickup point also returns `shipments`, `orders_delivered`, `orders_picked_up` and `last_shipment_number`                            | per department              |
| POST /delivery-notes · POST /invoices                                                                                    | A delivery note or an invoice filled in by hand: the API saves its PDF and CSV together in Documents and returns the PDF metadata with a nested `csv` document. An invoice carries no `number`: the API gives the next one of the series (400 if one is sent). A delivery note can name the order it delivers (`order_id`, same customer tax ID), and an order has one at most | `billing.issue` (administration) |
| GET /delivery-notes/unbilled?customer_id= · POST /invoices/from-delivery-notes (`date`, `due_date`, `customer_id`, `delivery_note_ids`, `installments`, `notes`) · GET /invoices?status=&customer_id= | One invoice for several delivery notes of the same customer (PED-02). The unbilled list gives the customer's delivery notes with no invoice and a live order, with the order total. The invoice takes the next number of the series and the lines of their orders with the price and VAT each kept, is recorded in `invoice`, sets `delivery_note.invoice_id` on the notes it groups, and saves its PDF and CSV in Documents like a hand-filled one. A note of another customer, of a cancelled order or already invoiced is refused. `installments` goes from 1 to the customer's `max_installments`. The list shows `pending`, `paid`, `overdue` and `voided` invoices from `v_invoice`, newest first, with how many delivery notes each groups | `billing.issue` (administration) |
| POST /collaborator-applications · GET /collaborator-applications/mine | A customer applies for a logistics service (`driver` or `pickup_point`) and sees their own applications (see [Marketplace and collaborators](#marketplace-and-collaborators)) | customer |
| GET /collaborator-applications?status=&service= · POST /collaborator-applications/{id}/approve · POST /collaborator-applications/{id}/reject · POST /collaborator-applications/{id}/revoke | Review of the logistics applications | `logistics.collaborators.approve` (logistics) |
| GET /collaborator-applications/{id}/id-image | Open the private tax ID image from a logistics application | `logistics.collaborators.approve` (logistics) |
| GET /agreements/sellers · GET/POST /agreements · GET /agreements/{id} · POST /agreements/{id}/proposals · POST /agreements/{id}/agree · POST /agreements/{id}/reject · POST /agreements/{id}/suspend · POST /agreements/{id}/terminate | Sales agreements with sellers and their negotiation history (see [Marketplace and collaborators](#marketplace-and-collaborators)). `GET /agreements/sellers` lists the active collaborators (`id`, `name`, `tax_id`) a negotiation can be opened with; the web offers them by name, and the signed contract is chosen among the files in Documents, so no internal number is typed | `marketplace.agreements.manage` (administration) |
| GET /marketplace/products · POST /marketplace/products/{id}/withdraw · POST /marketplace/sellers/{id}/withdraw | Marketplace supervision: the sellers' products, and withdrawing a product or a seller (see [Marketplace and collaborators](#marketplace-and-collaborators)) | `marketplace.agreements.manage` (administration) |
| GET/POST /seller/products · PATCH /seller/products/{id} | The seller's own products: list them, publish one and edit it (see [Marketplace and collaborators](#marketplace-and-collaborators)) | the account of an active collaborator (its own products only) |
| GET /seller/sales?from=&before=&limit=&offset= · GET /seller/payouts?from=&before=&limit=&offset= · GET /seller/agreement | The seller's own sales, payouts and agreement (see [Marketplace and collaborators](#marketplace-and-collaborators)) | the account of an active collaborator (its own data only) |
| GET/POST /orders?customer_id=&status=&from=&before= · GET/PATCH/DELETE /orders/{id}                                                    | Orders with their lines; each line keeps the product's price and VAT of that day, and the amounts come from `v_customer_order`. `origin_pickup_point_id` and `destination_pickup_point_id` are optional; in PATCH, `null` clears a point and a missing field leaves it. The same point twice or an inactive one answers 422. Each order lists its `shipments` with their `point_number`. Only a registered order without a delivery note changes, and DELETE cancels it. `from` (included) and `before` (not included) filter the list by order date, `YYYY-MM-DD` | `orders.manage` (administration) |
| POST /orders/manual (`customer_id`, `channel` `phone` or `email`, `notes`, optional `origin_pickup_point_id` and `destination_pickup_point_id`, `lines`: `product_id`, `quantity`) · GET /orders/customers?q= | Places a manual order with its shipment and invoice and emails the invoice (see [Manual orders](#administration)). Answers the order, the shipment's tracking code and price, the invoice document and its total, and `invoice_emailed`. The customers search lists active customers by name or tax ID, at most 20, with `can_ship` when their address is complete | `orders.manage` |
| GET /seller-payouts/pending · GET /seller-payouts?collaborator=&from=&before=&limit=&offset= · POST /seller-payouts | What each seller is owed, the payouts made, and marking a seller's pending sales as paid (see [Marketplace and collaborators](#marketplace-and-collaborators)) | `payouts.manage` (administration) |
| POST /invoices/{id}/payment-link                                                                                         | Payment link of an invoice                                                 | administration              |
| GET /rates | Rates for the new shipment form | `shipments.manage` |
| GET/POST /shipments · GET /shipments/{id} · PATCH /shipments/{id}/status · POST /shipments/{id}/cancel · POST /shipments/{id}/return · GET /shipments/{id}/label | Shipment list and lifecycle, and its printable label with the QR code. The detail includes `order_id`, `order_status` and `next_statuses`, the statuses the shipment can move to now | `shipments.manage`; `GET /shipments/{id}` also `shipments.view_delivery` |
| POST /shipments/prepaid/quote · POST /shipments/prepaid · GET /shipments/prepaid/{code}/receipt | Send a parcel: quote by weight and volume, prepayment with collection or drop-off and delivery, and the receipt (see [Send a parcel](#send-a-parcel)) | customer |
| POST /warehouse/scan (QR code) | Returns the shipment and the proposed vehicle. A `paid` parcel moves to `in_warehouse` first, and `received` is then `true` | `shipments.manage` |
| POST /warehouse/shipments/{id}/assignment (`vehicle_id`) | Accepts the proposed vehicle or another one that can take the parcel, and moves the shipment to `assigned` | `shipments.manage` |
| GET /routes?date= · POST /routes/propose?date= · PATCH /routes/{id} (confirm or reorder) | The day's routes with their estimated times, proposed by the system and confirmed by the logistics manager | `shipments.manage` |
| GET /simulator/routes?date= | The day's confirmed and in-progress routes for the simulator: `route_id`, the vehicle's `plate_number` as `vehicle`, `path_kind` and `path` as `[lon, lat]` pairs. `path` is the stored road geometry (`road`) or, while no geometry is stored, the warehouse followed by the located stops in order (`stops`). Routes with nowhere to go are left out | simulator token (service account with only `tracking.positions.send`) |
| GET /driver/todays-route · POST /driver/todays-route/start (scanned QR codes)                                                | Today's route, and its start after the load check                          | driver (`routes.drive`, or a collaborator approved as a driver) |
| POST /driver/todays-route/stops/{id}/close (done with the QR code, or failed with a reason)                                 | Closes the current stop. A delivery to the customer also needs `receipt` (`id_number`, `signature`): see [Proof of delivery](#proof-of-delivery) | driver (`routes.drive`, or a collaborator approved as a driver) |
| GET /driver/returns | Returns waiting to be picked up by the driver | `routes.drive`, or a collaborator approved as a driver |
| GET /pickup-point/parcels · POST /pickup-point/handover (QR code and `receipt`)                                          | Parcels waiting at the caller's own points; the handover, with the receiver's ID and signature, moves the shipment to `delivered` | user of an active pickup point, or a collaborator approved as a pickup point (its own active points) |
| POST /pickup-point/receive | Reads `drop_off_code`, weight in grams and dimensions in centimetres. A different price requires the customer's decision. The web includes the accepted total as `accepted_price_cents`; a stale total returns the current quote without receiving or charging the parcel. A successful response includes the printable label and any additional payment link or refund amount. | user of an active pickup point, or a collaborator approved as a pickup point (its own active points) |
| GET /public/tracking/{code} · GET /public/pickup-points                                                          | Tracking without an account and pickup point map                           | public                      |
| GET /store/products?q=&category= · GET /store/products/{id} · GET /store/featured · GET /store/categories                   | Store catalogue: search by name or description and category (up to 100, by name), one product, the featured products and the categories. Only active products with a price whose seller is active and has an agreement in force; never the stock number or the commission. The database has no category or featured column, so both are settings (PO, December 17): `store.featured_products` lists product ids in display order, and `store.category.<id>` holds `<PREFIX>:<name>`; a product is in the category whose prefix is the part of its reference before the first `-` | public                      |
| GET /account/shipments | The customer's latest 100 shipments, the newest first: `tracking_code`, `status` (`awaiting_drop_off` for a paid parcel its drop-off point has not received), `created_at`, `recipient_name`, `recipient_city` and `prepaid`, which is true when the shipment has a receipt | customer |
| POST /account/shipments · GET /account/shipments/{code}/label | A company registers a shipment for itself from its own systems, and gets its printable label with the QR code (see [Shipments from a company's systems](#shipments-from-a-companys-systems)) | customer of type `company` |
| GET /account/orders | The customer's latest 100 orders of every channel, the newest first: `id`, `number`, `date`, `channel`, `status`, `total_cents` (products with VAT plus shipping) and `tracking_code` | customer |
| GET /account/invoices · GET /account/invoices/{id}/pdf | The customer's latest 100 invoices, `id` (of the PDF), `number`, `date`, `due_date`, `total_cents`, `order_id` and `status` (null for the invoice of a manual order), and the PDF of one. They are the invoices of the customer's manual orders and the ones that group their delivery notes; an invoice filled in by hand only holds a typed tax ID, so it is not shown to any account. Someone else's invoice answers 404 | customer |
| GET /account/profile · PUT /account/profile (`name`, `last_name`, `phone`) | The customer's own details with `email`, `tax_id` and `type`, which do not change here. The name of the customer record follows the account's name unless administration wrote another one | customer |
| GET /account/address · PUT /account/address (`address`, `postal_code`, `city`) | The customer's own address, which a store order ships to, with `complete` when an order can ship to it. The cart asks for it when it is missing or incomplete and saves it before placing the order. PUT checks it like a shipment's recipient (address up to 200 characters, a 5-digit postal code, city up to 80), clears the stored coordinates and writes the change to the audit log | customer |
| POST /store/orders (`lines`: `product_id`, `quantity`) | Checkout of the store cart, which lives in the browser: creates the web order (number `W-` and 16 random characters, no employee) and its shipment from the first active warehouse to the customer's address, the cheapest parcel rate by the products' weight and no size, both `registered` until paid. Answers the order, the shipment's tracking code and price without VAT, `shipping_cents` (the shipping with 21% VAT, PO, December 18, 2026) and the total with shipping | customer |
| POST /payments/redsys/notification                                                                                           | Payment confirmation from the POS                                          | public, verified signature  |
| GET /payments/redsys/checkout/{reference}?proof= | The page that sends the customer to the Redsys POS for one pending payment; the `proof` in the link stands for the token | public, signed link |
| POST /store/orders/{id}/payment-link | Returns `{"url":"…"}` for the persisted web order, for its current total: the products with VAT plus the shipping of its shipment with 21% VAT (PO, December 18, 2026) | customer who owns the order |
| GET /store/orders/{id} | The owner's web order receipt with `order`, `shipment` (nullable), `shipping_cents`, `total_cents`, the actual `payment_status` (nullable) and `payment_matches_total` | customer who owns the order |
| GET /alerts?unread= · POST /alerts/{id}/read                                                                                | The caller's alerts, newest first, with the unread count; mark one as read | employee (own alerts)       |
| GET /dashboard/today | Daily dashboard (see [Common base](#common-base)): `date` (`YYYY-MM-DD`), `shipments` (`registered`, `delivered`, `incidents`) and `invoices` (`issued`, `issued_cents`, `overdue`) only for who holds the permission of their section, and `pending`, a list of `{"task", "count"}` with the tasks the caller can act on (`unread_alerts`, `collaborator_applications`, `agreements_negotiating`, `seller_payouts`), also those at 0. When a part cannot be computed, `unavailable` lists it (`shipments`, `invoices` or a task code) and the rest of the answer is still returned; the field is left out when everything worked | employee; each part per permission |

### Real time over WebSocket

When any WebSocket opens, the client's first message is a JSON text with its token: `{"token": "<jwt>"}`. If the token is missing or invalid, the server closes the connection with code 1008. Each socket requires a permission: `/ws/tracking` needs `tracking.view`, and `/ws/positions` needs `tracking.positions.send` (the simulator's token or a driver's access token). A collaborator approved as a driver has no roles: its application stands for the driver app's permissions, so it may open `/ws/positions` and `/ws/driver` but not `/ws/tracking`. The server also closes the socket with code 1008 when the token expires: the client gets a new access token with `POST /auth/refresh` and reconnects. The simulator reads its token from the `SIMULATOR_TOKEN` environment variable.

- `/ws/positions` (in): the driver PWA or the simulator sends `{vehicle, lat, lon, speed, timestamp}` every 5 seconds, with `timestamp` in the date format above. The exact protocol is in [ADR 0003](adr/0003-position-websocket-protocol.md). The position has an optional `simulated` flag: the API sets it to `true` for positions that arrive with the simulator's token, whatever the message says, and the panel receives it.
- `/ws/tracking` (out): the logistics dashboard receives positions, deviation alarms and status changes.
- `/ws/driver` (out): urgent alerts to the driver PWA, such as an order cancelled during delivery or a new return to pick up.
- The public tracking page (`web/public/track/`) polls `GET /api/v1/public/tracking/{code}` every 30 seconds; it does not need a WebSocket.

If the PWA loses its connection, it keeps positions and deliveries in the browser (IndexedDB) and sends them when it reconnects, with the original time in the same format.

**Simulator token.** Until the simulator publishes positions to NATS itself ([ADR 0009](adr/0009-event-driven-service-split.md), after the delivery), it uses a service account (an `app_user` of type `service`) with a role that only has the permission to send positions. The backend issues its token with `api --issue-simulator-token <USER_ID>`, which only works for an active `service` account whose only permission is `tracking.positions.send`, and the token is stored in `SIMULATOR_TOKEN`. It lasts 30 days, so the copy kept in each environment's secret store does not stop working overnight, and it is issued again before it expires. The API checks on every message that the account is still active. What it sends is recorded in the audit log under that account, and if the token leaks it is enough to deactivate the account.

## Domain events

Modules talk to each other through domain events. The API keeps its in-process bus, with the JetStream outbox adapter available for [ADR 0009](adr/0009-event-driven-service-split.md). With this adapter enabled, the API writes each event alongside the business change and the relay publishes it to `amason.<env>.<event>`. JetStream envelopes include the outbox row's `id`; the rest of the payload matches the in-process format. The alert consumer uses the id to recognise repeated deliveries. Events are defined once in `domain::events`. Vehicle positions keep their own channel ([ADR 0003](adr/0003-position-websocket-protocol.md)).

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
| `payment.confirmed`       | `order_id`, `payment_id`, `amount_cents`                                                              | store payments (PAG-01)         | order fulfilment, outbox                                                     |
| `user.disabled`            | `user_id`                                                                            | authentication                                                                  | APIs invalidate stale access tokens, audit log                                |
| `permissions.changed`     | `user_id`                                                                            | authentication                                                                  | APIs invalidate stale access tokens, audit log                                |
| `customer.provision_requested` | `user_id`, normalized customer fields | authentication | management creates the linked customer record |
| `customer.provision_finished` | `user_id`, nullable `customer_id` | management | authentication records the outcome and activates a successful account |
| `user.audit_recorded` | actor, action, entity, entity ID (empty for a denied request) and before/after fields | authentication | management writes the audit entry |
| `auth.customer_access_changed` | `user_id`, customer, driver, pickup-point and seller access flags | business services (API bridge until split) | authentication updates its local access projection |
| `shipment.registered`     | `shipment_id`, `tracking_code`                                                                       | shipments (ENV-01)              | event log                                                                   |
| `shipment.status_changed` | `shipment_id`, `from`, `to` (values of the shipment `status` column)                                 | shipments (ENV-02)              | event log, logistics panel (`/ws/tracking`)                                 |
| `shipment.cancelled`      | `shipment_id`, `during_delivery`                                                                     | shipments (ENV-02)              | event log, routes (remove the stop), driver PWA (`/ws/driver`, APP-04), alerts (NOT-01) |
| `route.confirmed`         | `route_id`, `vehicle`, `driver`                                                                      | routes (RUT-02)                 | event log, driver PWA                                                       |
| `vehicle.deviated`        | `vehicle`, `route_id`, `distance_m`                                                                  | tracking (TRK-02)               | event log, logistics panel, alerts (NOT-01)                                 |
| `delivery.completed`      | `shipment_id`                                                                                        | driver stops (stop closed)      | event log, shipments (status to `delivered`)                                |
| `logistics_application.submitted` | `application_id`, `collaborator_id`, `service` (`driver` or `pickup_point`)                  | collaborator applications (MKT-01) | event log, alerts (NOT-01)                                               |

A new event is added to this table and to `domain::events` in the same PR.

**Alerts (NOT-01).** The alerts module listens to these events and writes the `alert` rows behind the bell of the web. It writes one alert for each active employee whose roles grant the permission of the area, so each person reads their own: a shipment cancelled while `out_for_delivery` (`delivery_cancellation`) and a deviation (`route_deviation`) go to whoever has `tracking.view`, and a new logistics application (`logistics_application`) to whoever has `logistics.collaborators.approve`. The administrator only gets them through a role, or they would receive every alert of every area. `GET /alerts` returns `{"unread": 3, "alerts": [{"id", "type", "entity", "entity_id", "message", "is_read", "created_at"}]}` with the 50 newest alerts addressed to the caller or, with no user, to the caller's department; `?unread=true` lists only the unread ones. `POST /alerts/{id}/read` answers 204, also when it was already read, and 404 for an alert that is not the caller's.

## Security, permissions and audit

Permissions are always checked in the backend, never only in the interface. Every route declares the permission it needs. The `EmployeeAccess` extractor rejects with 401 a request without a valid access token or from an inactive user, and `RequirePermission<P>` (or `EmployeeAccess::allows`) rejects it with 403 if the user's roles do not grant the permission. An active user of type `admin` passes every check (PO decision, 2026-12-16): the administrator sees every section and can do everything, with no role needed. `CurrentUser` adds the user's email for the services that show it. Login and permissions belong to the API.

- **Authentication.** Passwords with Argon2id. A 15-minute JWT access token and an 8-hour refresh token (one working day). The details are in [Sessions and tokens](#sessions-and-tokens).
- **Permissions.** User → roles → permissions model, with the codes in the [permission catalogue](#permission-catalogue). No permission is granted automatically: the administrator creates the roles and each head of department assigns the roles of their department. The backend prevents a head from granting permissions over another department's data.

**User management.** `GET /users` accepts the optional filters `group`, `type`, `department_id` and `active`. `group` is the tab of the users screen: `system` (types `admin`, `employee` and `service`), `collaborators` (type `collaborator`, or a `customer` account with at least one service) or `customers` (a `customer` account with no service; a pending application does not count). Each row carries `services`, the list of `driver`, `pickup_point` and `seller` the account holds, from the same sources as `GET /auth/me`. `PATCH /users/{id}` accepts an `active` boolean. An inactive account cannot sign in. Managers can inspect available roles with `GET /roles` and a user's assigned roles with `GET /users/{id}`. They assign or remove a role with `PUT` or `DELETE /users/{id}/roles/{role_id}`. `GET /departments` returns `[{"id", "name"}]` sorted by name, so the users screen can show and filter departments by name: every department for the administrator, only their own for a head of department. Department heads manage only employees and roles in their department. Status and role changes are audited. `POST /users` for a user of type `collaborator` takes a required `collaborator` object (`type`, `tax_id`, `legal_name` and the optional contact fields of the application) that creates the `collaborator` record in the same transaction; the object is refused for any other type, and a tax ID already registered gets 409 `TAX_ID_TAKEN`.
- **Department rule.** Sales and accounting are part of Administration (also called management), not departments of their own (PO, December 18, 2026; script `0023`). Billing belongs to it: only it issues and reads delivery notes and invoices (`billing.issue`). Whoever does the accounting can see whether a shipment is delivered, paid or returned, but not its route or the vehicle's position. Customer service can see tracking.
- **Collaborators.** A collaborator only acts in the areas it was admitted to (see [Marketplace and collaborators](#marketplace-and-collaborators)). A pickup point only sees its own parcels: it receives prepaid shipments (checking weight and volume and labelling them) and hands parcels over by scanning their QR code. A seller can only manage its own products and sales.
- **Audit.** Each module's service writes to `audit_log` in the same transaction as the change, with the data before and after. The table only accepts inserts (the application's database role has no `UPDATE` or `DELETE` on it). The log records completed actions, processes started and abandoned, and failed procedures, of everyone except customers. Every request the API refuses with 403 is recorded at once as `denied`, with the person, the block of the path as the entity and the method and path as the process (#556). Only the administrator reads it (heads of department no longer do), filtered by person, block, action, result (`success`, or `error` for `denied`, `login_failed` and `failed`) and date, and the page reloads its first page every 15 seconds so new activity shows up on its own. The administrator exports what they query as CSV (UTF-8 with a BOM, `;` separated, columns `id;date;user_id;user_email;action;entity;record_id;process`) or PDF; the export itself is recorded in the log. Every successful login of an employee, the administrator or a collaborator (a customer account with a driver, pickup point or seller service included) is recorded as `login` on entity `user` (PO, 2026-12-21); customers' logins are not. The API already works this way; the web still shows the log section to heads of department, who get an error from the API, until [#366](https://github.com/Clanker-Ratch/amasOn-mono/issues/366).
- **Database.** Only the backend has the database credentials, which live in environment variables and never in the code or the repository. In the deployed environments, every secret (database URL, JWT secret, simulator token, DuckDNS token, mail credentials) is kept in the cloud's secret store and written to the server's environment file when the app starts.
- **Documents.** Files have UUID names. Local development uses a private directory. Deployed environments can use the document FTP server with explicit FTPS. Downloads go through the API, which checks the folder permission, and the document's own if it has one, and logs the access.
- **Data protection (GDPR and LOPDGDD).** HTTPS for all traffic. GPS positions are deleted after 30 days. A customer's data can be exported and deleted on request. Public tracking only shows status, approximate route and estimated time, never the name or full address.

### Sessions and tokens

There is one login for every account, and it opens the view of the account's type (see [Functional scope](#functional-scope)). Employees and administrators use Administration and Logistics, drivers and pickup points their views, customers My account and sellers their panel. Browsing the store and tracking a shipment need no login; buying in the store and sending a parcel need a customer account. Users of type `employee`, `admin`, `customer` and `collaborator` can log in; `service` accounts cannot. A collaborator who applied from a customer account keeps logging in with it. The web opens, in this order, the driver view for whoever has `routes.drive` or an approved driver application, the pickup point view for the account of an active pickup point (`pickup_point.user_id`) or a collaborator with an approved pickup point application, the seller panel (`/seller`) for a collaborator with an agreement in force, then the customer's account area (the store for a collaborator with no service yet, with the notice "Your application is pending."), the logistics panel for `shipments.manage` and the management web. The administrator always opens the management web. The installed PWA starts at the root of the web, which opens that same view.

**Login.** `POST /api/v1/auth/login` receives `{"email", "password", "client"}`. The email is trimmed and checked to look like an address. Employees and the administrator may write instead their user name, the part of their address before the `@` (`ana` for `ana@amason.com`), or their mail server address (`ana@dev.amas0n.me` in dev, `ana@amas0n.me` in prod): both mean the address in the database in `MAIL_INTERNAL_DOMAIN`, and only open a staff account, so they use one name and one password for the web and their mail (#551). Customers and collaborators log in with their email; the password must not be empty and is at most 1024 bytes. The answer is `{"access_token", "expires_in", "refresh_token"}` with `Cache-Control: no-store`. A wrong email, a wrong password, an inactive user and a locked account all get the same 401, and the API checks a password hash even when the email does not exist, so the answer does not tell which emails exist.

**Lock.** After 5 failed attempts in a row, the account is locked for 15 minutes. While it is locked, even the right password gets 401. A successful login resets the counter.

**Tokens.** JWT signed with HS256 and `JWT_SECRET` (at least 32 bytes, a different one in each environment, kept in the secret store). Claims: `sub` (user id), `iss` (`amason-api`), `exp` and `purpose`, which keeps each kind of token for its own use:

| Purpose | Lifetime | Used for |
|---|---|---|
| `access` | 15 minutes | `Authorization: Bearer <token>` on every REST request, and the first message of a WebSocket |
| `refresh` | 8 hours (one working day) | Only `POST /auth/refresh`, which returns a new access token |
| `simulator` | 30 days | Only `/ws/positions` (see [Simulator token](#real-time-over-websocket)) |

**Web and driver PWA.** Both are the same Angular application and send `"client": "web"`. The refresh token then never reaches JavaScript: it comes in the `amason_refresh` cookie (HttpOnly, Secure, `SameSite=Strict`, path `/api/v1/auth/refresh`). The access token is kept only in memory, never in `localStorage` or `sessionStorage`. The client keeps a marker with no token in `localStorage` that says this browser logged in and has not logged out (the cookie is HttpOnly, so JavaScript cannot see it). On start, only if the marker is there, and when a request gets 401, the client calls `POST /auth/refresh` once (the browser sends the cookie) and repeats the request; a visitor who never logged in makes no call, so the console shows no 401; if the refresh also fails, it goes to the login page. Clients that are not a browser, such as scripts and tests, send `"client": "mobile"` and receive the refresh token in the body. The default, when `client` is missing, is `web`.

**Current user.** `GET /auth/me` returns `{"id", "email", "name", "department", "is_department_head", "type", "permissions", "services"}`, where `permissions` is the list of codes the user's roles grant (empty for customers and collaborators) and `services` the views the account may open besides management and the customer area: `driver` and `pickup_point` for a collaborator with that application approved, `seller` for one with an agreement in force (from `v_collaborator`, whatever the account type), and `pickup_point` for the account of an active pickup point. The web uses it to show the menu and to guard the screens; the API checks the permissions again on every request.

**Logout.** `POST /auth/logout` deletes the refresh cookie. The access token stays valid until it expires (15 minutes at most).

**Passwords.** At least 10 characters and at most 1024 bytes, for new users and for changes. `POST /auth/password` receives `{"current_password", "new_password"}`. A wrong current password gets 422 `WRONG_PASSWORD` (not 401, so the client does not take it for an expired session) and counts towards the lock; a short new one gets 422 `WEAK_PASSWORD`. The change goes to the audit log without the hash. Deactivating a user blocks their tokens at once, because the API checks on every request and every refresh that the user is still active. Whether a password change or reset also ends the user's other sessions is pending the PO (see [Requirements pending PO approval](#requirements-pending-po-approval)).

### Permission catalogue

A permission code is `<module>.<action>` in English, and it is one row of the `permission` table. A new code is added to this table, to the database and to the route that checks it in the same PR. The web uses the same codes that `GET /auth/me` returns, never codes of its own.

| Code | Allows | Where it is checked |
|---|---|---|
| `billing.issue` | Create delivery notes and invoices by hand (administration) | `POST /delivery-notes`, `POST /invoices` |
| `customers.manage` | Create, edit and deactivate customers | `/customers` |
| `fleet.manage` | Create, edit and deactivate vehicles and their bases | `/vehicles`, `/warehouses` |
| `folders.manage` | Manage the grants of the shared drives of their department (heads of department). Creating and deleting folders only needs edit access since #427 | `PUT /folders/{id}/grants` in a shared drive |
| `logistics.collaborators.approve` | Approve, reject and revoke the applications of outside drivers and pickup points (logistics) | `/collaborator-applications` |
| `marketplace.agreements.manage` | Negotiate, agree, reject, suspend and terminate the sales agreements of sellers, and supervise the marketplace: list the sellers' products and withdraw a product or a seller (administration) | `/agreements`, `/marketplace/products`, `/marketplace/sellers/{id}/withdraw` |
| `orders.manage` | Register, edit and cancel orders, and place manual orders with their invoice (administration) | `/orders`, `/orders/manual` |
| `payouts.manage` | See what is owed to sellers and the payouts made, and mark payouts as paid (administration) | `/seller-payouts` |
| `settings.manage` | Create and edit pickup points | `/pickup-points` |
| `shipments.manage` | Register, cancel and return shipments, see the rates, scan parcels in the warehouse, and propose, confirm and reorder routes (the logistics manager holds it) | `/shipments`, `/rates`, `/warehouse`, `/routes` |
| `shipments.view_delivery` | See whether a shipment is delivered, without its route | `GET /shipments/{id}` |
| `routes.drive` | See the driver's own route of today, start it, close its stops and see its return pickups. A collaborator approved as a driver has no roles and does not need it | `/driver/todays-route`, `GET /driver/returns` |
| `tracking.view` | See the live map | `/ws/tracking` |
| `tracking.positions.send` | Send vehicle positions | `/ws/positions` |

`suppliers.manage` and `items.manage` are out of scope: the API no longer serves `/suppliers` or `/items` ([#365](https://github.com/Clanker-Ratch/amasOn-mono/issues/365)), and the codes do not join this catalogue. [ADR 0009](adr/0009-event-driven-service-split.md) sends drivers to `/driver` with `driver.route.view`; the code for that is `routes.drive`, as in this table.

A permission that belongs to a department only works for the employees of that department, even if a role of another one grants it. A permission that several departments need has no department: today `tracking.view`, for logistics and customer service. `orders.manage` has no department either, and administration holds it.

Documents work like Google Drive (#427). Every employee has a private **My drive**, a top-level folder created on first use with `drive_owner_id` set to them; only they see it, not even the administrator, unless they share something. Folders without `drive_owner_id` are **shared drives** of departments and the company, which the administrator sees whole. `GET /folders` returns every folder the caller can open with `"drive":"mine|shared|other"` (`other` = someone else's private drive shared with them) and `owner`. Grants are inherited: a grant on a folder opens everything inside it, and the highest level wins. There are three levels (#550). `view` lists and downloads. `edit` also uploads and creates folders, and renames, moves or deletes only items whose `owner_id` is the caller. `owner` can rename, move or delete any visible item in its scope. The administrator controls every item in shared drives. Private drives retain their permission and visibility rules. An editor cannot trash or move their own folder when it contains items owned by someone else. The API refuses insufficient access with 403 and records the denial. Only an owner or an authorised administrator or department head can add or remove an `owner` grant. Anyone with edit or owner access creates subfolders; only the administrator creates top-level shared folders. `GET /documents/shared` lists files shared on their own whose folder the caller cannot open, and those files download without the folder. Deleting a folder or a file moves it to the **trash** (`trashed_at`, `trashed_by`); a private drive root cannot be renamed or deleted. `GET /trash` lists what the caller trashed or what is in their drive, `POST /trash/folders/{id}/restore` and `POST /trash/documents/{id}/restore` bring it back, and seven days after trashing the files are deactivated for good. For now that purge runs when someone opens the trash, not as a scheduled job. A folder in the trash keeps its name, so a new folder with the same name in the same place gets `409 FOLDER_NAME_CONFLICT` until then. When an employee is deactivated, their drive moves into the drive of the active head of their department, as a folder named after them, and the head becomes its owner; without a head it stays where it is. There is no storage quota. The move routes take `{"folder_id":123}` and require permission to change the source item and edit or owner access at the destination. The rename routes take `{"name":"New name"}`. Folder moves stay within the same department and the same drive and cannot create cycles. In a private drive the owner and anyone with edit access set grants; in a shared drive the administrator, and department heads for folders of their own department. The same people can give a document its own permissions (`document_permission`): `PUT /documents/{id}/permissions` takes the whole list, `{"permissions":[{"role_id":10,"access_level":"view"}]}`, and an empty one returns the document to the grants of its folder. A document with its own permissions uses them instead of the folder's, and a document shared directly can be opened without its folder. A private drive owner and the administrator of a shared drive keep full control. A folder owner can change visible children. Other employees use the document's effective access level and its `owner_id` to rename, move or delete it. Besides roles, a folder or a document can be opened by one person, everyone in a department or everyone in the company (`folder_grant`, `document_grant`). `GET /folders/{id}/grants` and `GET /documents/{id}/grants` list every grant, roles included, as `{"type":"role|user|department|company","id":7,"name":"Ana Ruiz","email":"ana@amason.com","access_level":"view"}` (`id` and `name` are null for the company). `PUT` with `{"grants":[{"type":"user","id":7,"access_level":"edit"}]}` replaces the whole list, roles included. Any department can be named; `GET /documents/departments` lists them. These grants also open a folder of another department, while role grants keep the department rule. `GET /documents/people?q=` returns up to 20 active employees whose name or email contains the text, for any employee. Folder and document changes are audited.

Internal mail and Documents are open to every employee. Customers and collaborators never use the management web: they have no internal mail and no Documents, and the web sends them to their own view (PO, December 18, 2026). The log is for the administrator, and user and role management is for the administrator and the heads of department. The administrator passes every check, so `GET /auth/me` lists every code for them.

## Integrations

Every external integration sits behind a Rust trait with two implementations: the real one and a fake one for development and tests. This way the team works without depending on external services.

**Corporate mail.** Every employee and administrator has their own mailbox on the project's mail server (Stalwart, [ADR 0011](adr/0011-own-mail-server.md)), and no message is kept in the database: not the messages, the recipients, the read state nor the files (PO, December 21, 2026). The mailbox of `<name>@amason.com` (the address in `app_user`) is `<name>@<mail domain>`, `amas0n.me` in prod and `dev.amas0n.me` in dev. The mailbox's password is the employee's login password, so the same address and password open the web and any standard mail client (IMAP 993 and SMTP 465, with TLS) without a step of its own (#551). The API never knows that password: it copies the Argon2id hash of `app_user.password_hash` to the server, with the environment's own account, which may create, find, read and update accounts. It checks every 30 seconds, so a new employee or administrator gets their mailbox, and a changed or reset password reaches the server, within 30 seconds; a deactivated account, or an address that changed, keeps its mail but no longer opens it from a client. The API opens each mailbox with an app password of its own, which the server makes for it and it keeps only in memory. Sending is SMTP submission from the employee's mailbox, with a copy appended to its Sent folder; the inbox and Sent are read over IMAP on every request, and the read state is the IMAP `\Seen` flag. Mail between employees stays on the server and has no limit. Mail with the outside follows an allowlist, the same on the web, in any mail client and for incoming mail (#552). An outside address is allowed when it is the email of an active `app_user` of type `collaborator` or `customer` (the account is the approval, so customers can answer their invoices), or when the administrator put that address, or its whole domain, on the list. The list is managed by the administrator only, in Administration > Mail allowlist (`GET /mail/allowlist`, `POST /mail/allowlist` with `{"entry": "partner.com"}` or an address, `DELETE /mail/allowlist/{entry}`); entries are kept in `setting` under the key `mail.allow:<entry>`, a domain of our own is refused (422 `OWN_DOMAIN`), a repeated one is a 409 `ALREADY_ALLOWED`, and every change is audited (`create` or `delete` of `mail_allowlist`). Allowed mail leaves through the server (Resend relays it to other domains). From the web, a recipient that is not allowed gets 422 `RECIPIENT_NOT_ALLOWED` and nothing is sent. The server asks the API about every recipient before accepting it (`POST /internal/mail-hook`, HTTP Basic with `MAIL_HOOK_SECRET`, called only by the mail server): mail an employee sends from a mail client to an address that is not allowed, and mail from the Internet to an employee from a sender that is not allowed, are refused during the SMTP dialogue with `550 5.7.1`, so the sender is told at once. Bounces (empty sender) and mail to `postmaster` are not checked, a sender that uses one of our domains without logging in is refused, and system mail (invoices) goes from the environment's account to anyone. If the API does not answer, the server gives a temporary error and the sender retries, so nothing passes unchecked. Every refusal, on the web or on the server, is written to the audit log as `denied` of `message` with the channel (`web`, `client` or `incoming`), sender and recipient, for the employee who sent it or would have received it. Mail to an address without a mailbox is refused by the server. The API shows employees with their address in the database. A message id is the folder and the IMAP UID of the copy in the caller's mailbox, so the sender's copy and each recipient's have different ids, and a mailbox never opens another's messages. A mailbox belongs to an address: if an employee's address changes, the new address gets a new, empty mailbox. Where the environment has no mail server (`MAIL_ADMIN_URL` unset) the mail routes answer 503 `MAIL_UNAVAILABLE`, and a server that fails answers 503 `MAIL_UNAVAILABLE` or, when sending, `MAIL_SEND_FAILED`. The mail the system writes, such as invoices, goes through the configured SMTP account (the environment's account on the server, or Gmail where there is none) and is kept in no mailbox. In local development that SMTP is Mailpit, which captures emails and shows them in a web page without sending them.

**External mail origin (COM-06).** Inbox and message detail include `inbound_origin` for mail that came from outside the server, which the server marks with its `Authentication-Results` (the host named by `MAIL_VERIFIER`). The values are `verified` (the server verified the `From` domain: DMARC, or SPF or DKIM aligned with it), `unverified`, and `unverified_identity` (not verified, and the `From` uses one of our domains or the address of any account, even a former one). Mail sent from an account of the server has no `inbound_origin`: the server lets an account send only from its own address. The web labels these messages External and shows Unverified when the identity could not be verified.

**Mail attachments (COM-09).** A message can carry files, internal or external. `POST /messages` takes the JSON message, or `multipart/form-data` with the same JSON in a `message` field and each file in a `file` field. A message has at most 5 files, each at most 10 MiB and together at most 15 MiB. Only PDF, images (PNG, JPEG, GIF, WebP), plain text, CSV and office documents (DOCX, XLSX, ODT, ODS) are accepted; a file sent as `application/octet-stream` is judged by its extension. The API answers 422 (`ATTACHMENT_TYPE_NOT_ALLOWED`, `TOO_MANY_ATTACHMENTS`, `INVALID_ATTACHMENT`) or 413 (`ATTACHMENT_TOO_LARGE`, `ATTACHMENTS_TOO_LARGE`) and sends nothing. The files travel inside the message and are kept only in the mailboxes, never in the document storage or the database. `GET /messages/{id}` lists them as `attachments: [{id, name, mime_type, size_bytes}]`, where `id` is the file's position in the message (from 1), and `GET /messages/{id}/attachments/{attachment_id}` downloads one from the caller's own mailbox (anyone else gets 404). The file is served as a download (`application/octet-stream`, `nosniff`), and every download is written to the audit log (`download`, entity `message_attachment`, the message id, and the file's position and name in `data_after`). Mail from outside shows every file it carries.

**Document storage (FTP).** The teacher requires a real FTP server. Employees log in to the documents' FTPS server (`api --ftp-service`, [ADR 0012](adr/0012-per-user-ftps-server.md), #548) with their own user name or email and password from any FTP client, with the same lock after failed attempts as the web; anonymous logins are refused. It shows the folders they can reach in Documents (their private drive, the shared drives and what was shared with them, and a read-only `Shared with me` folder for files shared on their own) with the same rules: view lists and downloads, edit also uploads and creates folders and renames or deletes only what the user owns, and owner (the owner of a private drive, the administrator in a shared drive, or an `owner` grant) renames and deletes anything. Deleting moves to the trash, a file is at most 10 MiB and is stored whole (no resumed uploads), and two files with the same name in a folder are shown as `name~id`. Every login, logout, failed login, listing (`read` of `folder`), download, upload, new folder, rename, delete and refusal (`denied`, a 550 to the client) is in the audit log with `"channel": "ftp"`. Explicit TLS is required on the control and data connections when a certificate is configured. The API reads and writes documents behind a storage trait. Local development uses `DOCUMENT_STORAGE_DIR`. The FTP backend defaults to explicit FTPS with certificate validation. Plain FTP requires an explicit configuration change. See [ADR 0008](adr/0008-document-storage-over-ftps.md).

**Payments with Redsys.** The Redsys test environment (sandbox) is used for the whole project. The backend creates the payment request, signs it with HMAC-SHA256 (key derived with 3DES from the order number, as Redsys requires) and redirects to the POS. Redsys confirms the payment by calling `/payments/redsys/notification`. The backend verifies the signature before marking the payment as collected. It is used to pay for store orders, shipments, returns and pending invoices. A store order is paid with its shipping, because it always ships with amaSón (PO, December 18, 2026). A store order in `registered` moves to `in_logistics` after a matching confirmed payment, and its shipments move to `paid`. The same transaction records the `payment.confirmed` event for fulfilment.

**Maps and routes.** Maps with Leaflet and OpenStreetMap tiles. Addresses are converted to coordinates (geocoding) only once, when the customer or the shipment is created, with Nominatim, respecting its limit of one request per second, and the result is stored. A shipment's address is looked up after the shipment is saved, so a slow or failed lookup never blocks the registration: it stays without coordinates. Distances and times between stops are calculated with OSRM in our own container with the Andalusia map, at no cost per request.

**Warehouse scanners.** QR scanners that work as a keyboard (USB or Bluetooth) type the code into a field of the management web. They need no specific integration. In the driver PWA, the phone's camera reads the QR code through the browser.

**Excel import (optional).** An `amason-importar` command reads Excel files with the `calamine` crate and creates customers and items. It is in the product backlog and depends on the customer sending a sample Excel file and confirming that they want to migrate.

## Routes, assignment and simulator

The system proposes and a person confirms. This meets both what logistics asked for (automation) and what the boss and management asked for (manual control of every step). Nothing goes out for delivery without the manager's confirmation.

**Assignment in the warehouse.** When a QR code is scanned, the backend picks the proposed vehicle with these rules, in this order:

1.  Discards vehicles marked as not available and unavailable drivers. Who drives each vehicle is set by the system, not by hand: the first time a day's vehicles are needed, every available driver without a vehicle that day gets a free vehicle in service that their licences allow, pairing first the vehicles that the fewest free drivers can drive (stored as `automatic` in `vehicle_assignment`; Scrum Master, December 21, 2026, #526). Assignments that already exist for the day are kept.
2.  Discards vehicles whose remaining load or volume cannot take the parcel (a motorbike cannot carry 50 kg).
3.  Of the rest, picks the one whose existing stops are closest to the destination (distance calculated in the backend).
4.  The screen shows the proposed vehicle in large type. The operator accepts it or picks another.

**Collections and the second route (#588).** Proposing the routes also adds a `pickup` stop for every `paid` parcel to collect that no stop covers yet. They are shared among the vehicles whose route can still change (none, or only proposed) with the same rules as the warehouse assignment: capacity first, then the closest stops. A collection stop shows the sender's name and address, closes by scanning the parcel's QR code without a signature, and leaves the shipment `paid` until the warehouse scans it. When the last stop of a route is closed, or a proposal finds that the remaining ones were cancelled, the route becomes `closed`, so the same vehicle can get its delivery route that day.

**Route calculation.** For each vehicle, the order of stops is calculated with the nearest-neighbour algorithm followed by a 2-opt improvement, using the OSRM time matrix. With dozens of stops per van and 10 vans, it takes under a second in Rust. If time allows, it can be replaced by a route solver with time windows. The estimated time of each stop = departure + OSRM times + a configurable fixed time per delivery. Once confirmed, the route has fixed stops that the driver cannot skip in the app.

**Load check before leaving.** When loading the vehicle in the warehouse, before starting the route, the driver scans in the PWA the QR code of every parcel assigned to the route, to check that all of them are on board and none belongs to another route. If a parcel of the route is missing or a scanned parcel is not on it, the app does not let the driver start the route until the load matches or the manager authorises the start, and the logistics manager receives an alert.

**Deviation alarm.** With each position received, the backend calculates the distance to the route line (`geo` crate). If it exceeds the route's threshold (2 km by default, configurable up to 10 km) for more than 2 minutes in a row, an alert is created and sent to the logistics dashboard. The minimum time avoids false alarms caused by poor GPS.

**Cancellation during delivery.** When a shipment in the `out_for_delivery` state is cancelled, its stop is removed from the route and an urgent alert is sent through `/ws/driver`. The app shows it full screen with a sound and blocks the delivery of that QR code.

**Simulator.** The `simulator` binary of the workspace. With `--api-url` (or `SIMULATOR_API_URL`) it reads the day's confirmed routes from `GET /simulator/routes` with `SIMULATOR_TOKEN` and, for each vehicle, moves along the route's path at 30 km/h, sending its position to `/ws/positions` every 5 seconds, just like the real app. The path is the road geometry when the route has one stored and straight lines between the warehouse and the stops otherwise; calculating and storing the OSRM geometry when a route is confirmed is not built yet. The positions carry the plate of the vehicle and are flagged as simulated. Options: `--vehicles 10`, `--speed 10` to speed up time, `--date` and `--deviation <plate>` to force a deviation and show the alarm. Without `--api-url` it drives 10 fixed routes in Málaga (`van-1` to `van-10`), which is how it runs while there are no routes. The "I'm stranded" test of the issue is out of scope (PO, December 16, 2026).

**Vehicles.** A vehicle is a plate with its type, its base, its load and its volume, and it is either available or not. The web offers two types, van and minivan (#555); vehicles registered with another type keep it. Bases are managed in Routes › Bases. Fleet maintenance and MOT, a screen to change who drives each vehicle, the "I'm stranded" button and the automatic rescue are out of scope (PO, December 16, 2026). The daily pairing of drivers and vehicles is automatic (see Assignment in the warehouse, #526). The fleet tables of the database stay as they are, but the product does not use them beyond the vehicle and its status.

## Marketplace and collaborators

The online store (amaSón store) is a **marketplace**: amaSón has no items of its own, and every product in it is published and sold by an outside seller (PO, December 16, 2026). Logistics and the marketplace are separate areas. Following the modular design principle, each area has its own tables and backend module, so either one can be removed without touching the other. The Product Owner approved this section on December 15, 2026.

**Collaborators.** A collaborator is an outside person or company that works with amaSón in logistics, in sales or in both. Any customer can apply to become one. Each area has its own admission process, and the two run separately: being admitted to one does not admit the collaborator to the other.

| Kind | Who | Admission | Decided by |
|---|---|---|---|
| Logistics collaborator | A driver or a pickup point | The collaborator applies for each service (`driver` or `pickup_point`) and logistics reviews the application. A shop applies to be a pickup point through a public form with its tax ID, name, address, opening hours and capacity | Logistics manager |
| Sales collaborator (seller) | A person or company that sells through our website | Validation of the collaborator and negotiation of an agreement (commission, payout day, start date and signed contract) | Administration |
| Both | The same collaborator | Both processes, each on its own | Each area for its part |

**Application API.** `POST /collaborator-applications` takes `{"service", "collaborator"}`, where `service` is `driver`, `pickup_point` or `seller`. `collaborator` holds the details of the person or company (`type` `individual` or `company`, `tax_id`, `legal_name` and optionally `trade_name`, `email`, `phone`, `address`, `postal_code` and `city`). It is required on the customer's first application, which registers the customer as a collaborator, and refused afterwards. A `pickup_point` application also takes `"pickup_point": {"address", "postal_code", "city", "latitude", "longitude", "opening_hours"}` (hours optional), which the customer marks on a map; it is required for that service and refused for the others. It is saved as an inactive `external` pickup point of the collaborator, named after it. Approving the application activates its latest point (409 `PICKUP_POINT_LOCATION_MISSING` when it has none), revoking it deactivates the collaborator's active points, and rejecting it leaves the point inactive. The applications include that location as `pickup_point` (null for other services), and `GET /pickup-points` includes the read-only `collaborator_id`. A collaborator has at most one pending or approved application for each service, or the API answers 409 `APPLICATION_ALREADY_OPEN`. A tax ID already registered gets 409 `TAX_ID_TAKEN`, and a deactivated collaborator gets 409 `COLLABORATOR_INACTIVE`. Each new driver or pickup-point application publishes `logistics_application.submitted`. Seller applications go to `seller_application` (script 0013), separate from the logistics review queue. `GET /collaborator-applications/mine` includes the caller's applications of all three kinds and reports existing collaborator registration in `X-Has-Collaborator`. `GET /collaborator-applications/details` returns the caller's saved collaborator details (`type`, `tax_id`, `legal_name`, `trade_name`, `email`, `phone`, `address`, `postal_code`, `city`), so a collaborator confirms them before a new application, and answers 404 when the customer is not a collaborator. Logistics `approve`s or `reject`s a pending application and `revoke`s an approved one. `reject` and `revoke` take `{"reason"}`, which is required. An action the status does not allow gets 409 `APPLICATION_STATUS`. A rejected or revoked service can be applied for again. Every decision goes to the audit log as `logistics_application`. Pickup-point capacity and opening hours have their own database script and are separate from this application form.

**Tax ID image (PO, December 18, 2026).** The first application uses `multipart/form-data`: the `application` field holds the JSON above and `id_image` holds one JPEG, PNG or WebP of at most 10 MiB. The server identifies the format from the bytes and rejects a missing, invalid or oversized image. Later applications use JSON without an image. The server keeps one private image per collaborator through the document storage backend, outside Documents and without a folder or document row. Only a reviewer with `logistics.collaborators.approve` can retrieve it through `GET /collaborator-applications/{id}/id-image`; the response is an image with private, no-store caching, and every successful retrieval records a `read` of `collaborator_id_image` using the logistics application ID in the audit log. Older, imported collaborators with no uploaded image receive a 404 from that route. Customers cannot retrieve the images. The seller review screen is outside this scope.

**Selling.** Only a seller with an agreement in force can publish products. Each sale keeps the commission of the agreement in force at that moment. When an agreement is suspended or terminated, the seller's products stop being sold.

**Agreement API.** `POST /agreements` opens a negotiation with amaSón's first proposal: `{"collaborator_id", "commission_pct", "payout_day", "start_date", "comment"}`, with the commission from 0 to 100 and at most two decimals, the payout day from 1 to 31 and the date as `YYYY-MM-DD`. `POST /agreements/{id}/proposals` adds a counter-proposal with the same terms and `"proposed_by": "amason"` or `"collaborator"`: administration records the seller's answers too. Proposals are only added, so `GET /agreements/{id}` returns the whole negotiation in `steps`. `POST /agreements/{id}/agree` takes `{"contract_document_id"}`, the signed contract already uploaded to Documents, and accepts the last proposal: its terms become those of the agreement. `reject` (while negotiating), `suspend` (an agreed one) and `terminate` (agreed or suspended, ending it today) take `{"reason"}`, which is required. A seller has at most one agreement in negotiation and one agreed or suspended: otherwise the API answers 409 `AGREEMENT_ALREADY_NEGOTIATING` or `AGREEMENT_ALREADY_IN_PLACE`, and an action the status does not allow gets 409 `AGREEMENT_STATUS`. Whether a seller can sell is decided by the database from the agreement in force (`v_sales_agreement.in_force`), so suspending or terminating an agreement stops its sales at once. Every change goes to the audit log as `sales_agreement`.

**Payouts.** The seller receives the sale price minus the commission of its agreement. Administration sees the pending payouts and their history. There is no monthly volume threshold (PO, December 17, 2026). A sale is owed to its seller once its order is `delivered`; sales of orders on their way, cancelled or returned are not. The sale is the price without VAT, and the commission of the line's agreement is rounded to the cent on each line, as in `v_seller_payout`.

**Payout API.** `GET /seller-payouts/pending` returns one row per seller with sales owed: `collaborator_id`, `legal_name`, `trade_name`, `tax_id`, the last four characters of the IBAN (`iban_last4`), the `payout_day` of its latest agreed agreement, `sales_count`, `sales_cents`, `commission_cents`, `amount_cents` and the dates of the oldest and newest sale (`first_sale_date`, `last_sale_date`). `POST /seller-payouts` takes `{"collaborator_id", "transfer_reference", "amount_cents"}` and pays every sale owed to that seller at once: the reference of the bank transfer is required (at most 40 characters, unique), and `amount_cents` is the amount administration saw. The API answers 409 `PAYOUT_AMOUNT_CHANGED` if it no longer matches, `PAYOUT_NOTHING_PENDING` if nothing is owed and `PAYOUT_REFERENCE_TAKEN` if another payout has that reference. `GET /seller-payouts` lists the payouts made, newest first, with the same amounts, `paid_at`, `transfer_reference` and who recorded it (`recorded_by_email`), filtered by seller (`collaborator`) and by payment date (`from` included, `before` not), with `limit` (1 to 100, 50 by default) and `offset`. Marking a payout goes to the audit log as `seller_payout` with the order lines it paid. Paying only records it: the API sends no transfer.

**Seller panel.** An admitted seller has a panel in the Marketplace block to publish and edit its products and to see its sales, its payouts and its agreement.

**Seller product API.** The seller is the active collaborator whose user is the caller, a customer account or a collaborator account; any other caller gets 403. A seller only reaches its own products, and another seller's product, or an own product of amaSón, gives 404.

- `GET /seller/products` lists every product of the seller, on sale or not, by name: `id`, `reference`, `name`, `description`, `price_cents`, `vat_rate`, `weight_g`, `stock` and `active`.
- `POST /seller/products` publishes a product with `{"reference", "name", "price_cents"}` and optionally `description`, `vat_rate` (one of the Spanish rates, 21, 10, 4 or 0, chosen from a dropdown; 21 by default, PO, December 18, 2026), `weight_g` (more than 0) and `stock` (0 or more). The reference is at most 40 characters and unique, or the API answers 409 `REFERENCE_TAKEN`; the name is at most 150. It answers 201 with the product, which is on sale at once.
- `PATCH /seller/products/{id}` changes only the fields it sends, and `null` clears `description`, `weight_g` or `stock`. `{"active": false}` takes the product off sale. A seller cannot put back on sale a product that is off the marketplace (409 `PRODUCT_INACTIVE`), because administration may have withdrawn it and the database does not record who did; to sell it again the seller publishes it anew.
- Publishing and editing need an agreement in force, or the API answers 409 `NO_AGREEMENT_IN_FORCE`. Taking a product off sale is always allowed.

Every publication and change goes to the audit log as `product`, with the seller's user. Each sale keeps the agreement in force at that moment, and so its commission: the database fills in `order_line.agreement_id`.

**Seller panel API.** Sales, payouts and agreement are read-only, and the caller is the same seller as in the product API (any other caller gets 403). A seller only sees its own data. The amounts are the ones administration sees in `GET /seller-payouts`: the sale is the price without VAT, and the commission of the line's agreement is rounded to the cent on each line.

- `GET /seller/sales` lists the seller's sale lines, newest order first: `line_id`, `order_number`, `order_date`, `order_status`, the product's `reference` and `product_name`, `quantity`, `unit_price_cents`, `sales_cents`, `commission_pct`, `commission_cents`, `amount_cents` (sale minus commission) and `payout_id`, which is `null` until the sale is paid. The seller is owed a sale once its order is `delivered`. Optional filters: `from` (included) and `before` (not included), both `YYYY-MM-DD` dates of the order, with `limit` (1 to 100, 50 by default) and `offset`.
- `GET /seller/payouts` returns `pending`, what is owed and not paid yet (`sales_count`, `sales_cents`, `commission_cents`, `amount_cents`, `first_sale_date`, `last_sale_date`), with the `payout_day` of the seller's latest agreed agreement and `next_payout_date`, the first day from today (Madrid) that is the payout day, which in a shorter month is its last day; both are `null` if the seller never had an agreed agreement. It also returns `payouts`, the payouts made, newest first, with `id`, `paid_at`, `transfer_reference` and the same amounts. `from`, `before`, `limit` and `offset` work as in `GET /seller-payouts` and only filter `payouts`.
- `GET /seller/agreement` returns the agreement that matters now: the one agreed or suspended, else the one being negotiated, else the latest that ended. It carries `id`, `status`, `in_force`, the terms (`commission_pct`, `payout_day`, `start_date`; those of the accepted proposal, or of the last one while negotiating), `end_date`, `status_reason`, `contract_document_id` and `steps`, the whole negotiation with `sequence`, `proposed_by`, the terms and `comment`. A seller that never had an agreement gets 404.

**Delivery.** amaSón Logistics delivers the marketplace orders. The marketplace talks to logistics only through the API, as any other client would, so the two areas stay separate.

**Supervision.** Every action of a collaborator, and every decision about one, goes to the audit log, and management supervises the marketplace through it. Administration, with higher permissions, can at any moment withdraw a collaborator's permissions, suspend an agreement or take any product off the marketplace. Those actions are recorded too.

**Supervision API.** Administration supervises the marketplace with `marketplace.agreements.manage`:

- `GET /marketplace/products` lists the products of every seller (own products, without a seller, are not part of the marketplace), ordered by seller. Optional filters: `seller_id`, `q` (text in the product's name or reference, or in the seller's legal name, trade name or tax ID) and `active`. Each product carries its seller (`id`, `name`, `tax_id`) and the status of the seller's agreement in force (`agreed`, `suspended` or `null`).
- `POST /marketplace/products/{id}/withdraw` takes a product off the marketplace (`active` becomes false). An optional `{"reason": "..."}` of up to 255 characters goes to the audit log. A product already withdrawn gives 409, and an own or unknown product 404.
- `POST /marketplace/sellers/{collaborator_id}/withdraw` withdraws a seller's permission to sell: its agreed agreement becomes `suspended`, with the required `reason` in `status_reason`, and every product it still has on the marketplace is withdrawn. A seller without an agreed agreement gives 409. A suspended agreement can be resumed later; a terminated one cannot.

Every withdrawal writes an `update` entry to the audit log in the same transaction: one for the agreement and one for each product.

**Data model.** The database has these tables ([`data-model.md`](data-model.md)), which keep the shared part in one table and each area in its own tables:

- `collaborator`: individual or company, unique tax ID, legal and trade name, contact details, address, IBAN for payouts and active. Rows are never deleted. Each collaborator has one user account (`collaborator.user_id`, unique), so a company has one account, not several.
- Logistics: `logistics_application` (collaborator, service, status `pending`, `approved`, `rejected` or `revoked`, reviewer, date and reason). An outside driver is a `driver` whose user is a collaborator with an approved driver application. `pickup_point` points to its collaborator; an own point has none.
- Sales: `sales_agreement` (status `negotiating`, `agreed`, `rejected`, `suspended` or `terminated`, signed contract, who negotiated it) and `sales_negotiation_step` (each proposal: commission, payout day and start date; the accepted one is in force). A product with `collaborator_id` belongs to a seller, and each order line keeps the agreement it was sold under and the payout (`seller_payout`) it was paid in.
- New alert types: a pending logistics application, for the logistics manager, and a change in a negotiation, for administration.

**Permissions.** The logistics manager approves applications with `logistics.collaborators.approve`, and administration negotiates agreements with `marketplace.agreements.manage`. They join the [permission catalogue](#permission-catalogue) in the PR that adds the routes that check them.

## Requirements pending PO approval

The client asked for the following in the meetings, and this specification did not cover them yet. They are written here so the Product Owner can review them. Each one has the status **Pending PO approval**: nobody starts one until the PO approves it and it has an issue. Once approved, a requirement moves into the section of the document it belongs to, and its row is removed from this list. Some need new tables or columns, which are agreed with the database team first.

Priority is a proposal (must, should, could), for the PO to confirm.

### To add

| Area | Requirement | Proposed priority | Status |
|---|---|---|---|
| Users | Administration can reset a user's password; the user must change it at the next login. Both actions go to the audit log. | must | Pending PO approval |
| Documents | Heads of department can read the documents of every department, and edit only those of their own. | must | Pending PO approval |
| Documents | A document can be linked to a customer, an order or an employee, and found by name, type or linked record. | should | Pending PO approval |
| Documents | Deleting a document sends it to a trash, where it can be restored for one week before it is removed for good. | should | Pending PO approval |
| Mail | Incoming external mail goes through a basic rule-based spam check (blocked words, links, repeated sender). | must | Pending PO approval |
| Master data | Employee records: first name, last name, email, ID number, address, phone, photo, department and status (active or inactive), linked to the user account when there is one. Deactivating an employee deactivates the account. Personal data needs the administration permission. | must | Pending PO approval |
| Master data | Lists of customers and employees with search, combinable filters, sorting and pagination. | must | Pending PO approval |
| Master data | The customer record also has first name, last name and photo. | must | Pending PO approval |
| Orders and billing | An order has several items and can leave in several packages; orders placed by hand from management (manual orders, by phone or email) are registered the same way. Order states: in preparation, prepared, shipped, out for delivery, received, problem. | should | Approved by the PO (2026-12-17) |
| Orders and billing | Delivery notes and invoices are filled in by hand (dates, customer, lines, VAT and notes; the number too for a delivery note). An invoice number cannot be typed: the API gives the next one of a yearly series, `F` + two-digit year + `-` + four digits from `0000` (F26-0000, F26-0001...), and a new year starts again at `0000` (PO, 2026-12-18). The last number of each year is kept in `setting` (`invoice_number_YYYY`) and taken in the same transaction, so a failed issue does not use a number. The API draws a one-page PDF and keeps it in the shared "Delivery notes" or "Invoices" folder of Documents, which holders of `billing.issue` can read, and writes it to the audit log. The administration department issues them with `billing.issue`, and the administrator too. | should | Approved by the PO (2026-12-16) |
| Orders and billing | Manual orders: an employee places the order of a customer who calls or writes; the order goes to logistics with its shipment, the customer gets the invoice by email and the sale counts for the seller (PED-03). | should | Approved by the PO (2026-12-17) |
| Orders and billing | Invoice several delivery notes of one customer at once: pick the customer's unbilled delivery notes, issue one invoice that lists all of them, and see the invoices as pending, paid, overdue or voided (PED-02). The invoice is not linked to payments yet. | could | Pending PO approval |
| Orders and billing | Claims, refunds and cancellations linked to a shipment or an order. A refund is the price minus the shipping cost. | should | Pending PO approval |
| Warehouse | A lost or damaged parcel is recorded as an incident on its shipment. | should | Pending PO approval |
| Customers | Without an account, using only the tracking code, a customer can cancel a shipment that is not delivered yet and request a return of a delivered one. Cancelling a shipment out for delivery alerts the driver. | must | Pending PO approval |
| Customers | The public tracking page shows the van on a map when fewer than 7 stops remain before the customer's stop, and hides it once delivered. Only the van is shown, never other stops or addresses. | should | Pending PO approval |
| Customers | The customer gets an email when their shipment changes status or its estimated time changes noticeably, triggered by the `shipment.status_changed` event. | should | Pending PO approval |
| Dashboard | The management dashboard shows delivery effectiveness (delivered against failed). | should | Pending PO approval |
| Routes | Administration can add, remove or move stops on a confirmed route. If a new stop is far off the route, the system warns without blocking, recalculates the estimated times and alerts the driver. | should | Pending PO approval |
| Routes | Return pickups go on the same route as deliveries. | should | Pending PO approval |
| Driver PWA | Recipient absent: the driver records the attempt and the recipient is notified. After 2 attempts the parcel goes back to the warehouse. | should | Pending PO approval |
| Driver PWA | Messages to the driver from the management web, not only cancellation alerts. | should | Pending PO approval |
| Pickup points | A parcel left more than 3 days at a point goes back to the warehouse. (Each point's capacity and opening hours are in [Functional scope](#functional-scope).) | must | Pending PO approval |
| Returns | The customer requests the return with a reason (does not work, wrong item, broken, found it cheaper). The return shipping is paid before pickup; until then, the driver PWA and the pickup point cannot accept it. | must | Pending PO approval |

**Out of scope** (PO, December 16, 2026): supplier and item management, stock movements and the minimum-stock alert, because amaSón has no items of its own; purchasing; the PIN at delivery (PO, December 17); fleet maintenance and MOT, the daily vehicle assignment by licence, the "I'm stranded" button and the automatic rescue.

### To confirm with the PO

These were mentioned without enough detail, or they conflict with what this document says. The PO decides whether they go in and how.

| Topic | Question |
|---|---|
| Staff management | Does anything of schedules, holidays, contracts or payroll go in? If it does, a calendar per employee and contracts stored as documents would be the minimum. |
| Accounting | Accounting lives inside Administration, not in a department of its own. Income, expenses, budgets and taxes: do they go in? If they do, issued and received invoices and a VAT summary would be the minimum. |
| Invoices | Manual (decided 2026-12-16), except the invoice of a manual order, which is issued with it (PED-03, 2026-12-17). A delivery note can name the order it delivers (PED-01); linking invoices to payments stays open. |
| Order states | The approved requirement lists in preparation, prepared, shipped, out for delivery, received and problem, and `customer_order.status` accepts them since script 0012, next to registered, in logistics, delivered, cancelled and returned. The API moves an order by its parcels (see [Administration](#administration)) and does not write in preparation, prepared, received or problem until the PO says when they apply. Several packages per order also waits for that. |
| Payments | Cash, card, instalments and an accumulated monthly charge, and Redsys for every payment? |
| Store order shipment | PUB-07 ships a store order from the first active warehouse to the customer's own address, with the cheapest parcel rate for the products' total weight (a product without a weight counts as nothing), because products have no size. Should the seller send it, may the customer give another address, and is shipping charged to the customer? |
| Customer history | A full history per customer in the first version? |
| Document versions | Is a version history of each document needed? |
| Return deadline | The client mentioned 3 days from reception; the law gives 14. |
| Return labels | Who puts the QR label on a return: the driver, who carries it printed and sticks it on at pickup, or the customer? If it is the driver, who prints it and when? |
| Route deviation | The client mentioned about 50 km; this document says 2 km by default and 10 km at most. At least allow configuring it up to 50 km. |
| Long stops | A stop timer the driver starts, instead of detecting a stopped vehicle automatically? |
| Estimated time | Estimated by distance, as the client described, instead of OSRM times? |
| Parcel reception | "Register parcel reception" in the driver app: is it the load check before leaving, or something else? |
| Driver and customer chat | Is it needed? |
| Order management panel | What does an "automated order management panel" mean for the client? |
| Backups | Daily backups of the database: who runs them? |
| Ending sessions | Should a password change or reset end the user's other sessions at once? It needs a `token_version` column in `app_user` that goes into every token and is checked on each request. Without it, the other sessions end when their refresh token expires (8 hours at most). |

## Deployment, environments and performance

The API, the web and the supporting services fit on a single small server per environment with Docker Compose. The database is not on that server: it is on the shared MariaDB server, and both environments use the same one (see [Data model](#data-model)). Everything is free: no paid cloud resources and no paid domain.

**Environments.**

- **Local development:** `docker compose up` starts Mailpit. The API connects to the shared MariaDB server through `DATABASE_URL`, runs with `cargo run`, and the web runs with the Angular development server (`ng serve`). OSRM joins the local Compose when route calculation is built. A seed script fills the database with made-up data (customers, items, 10 vans, shipments).
- **`dev`:** built from the `dev` branch and running at `https://dev.amas0n.me`. Because Oracle Cloud had no free ARM capacity in Madrid, it runs on one Google Cloud VM (`e2-medium`: 2 vCPU and 4 GB, `europe-southwest1`, paid by the free trial credit) with a static IP. Only ports 80 and 443 (web) and 21 and 30000-30009 (FTP) are open; SSH goes only through Google's IAP tunnel. The VM is described with Terraform in `infra/gcp` and its secrets are in Google Secret Manager ([ADR 0007](adr/0007-environments-mail-and-documents.md), [`deployment.md`](deployment.md)).
- **`prod`:** built from `main`, on a second Google Cloud VM like `dev` (`infra/gcp`), at `https://amas0n.me`. Until the `prod` tables exist it reads the `dev_` ones, so its data is the same as `dev`'s ([`deployment.md`](deployment.md)).

**How an environment runs.** The Compose file in `infra/deploy` runs Caddy (automatic HTTPS with Let's Encrypt and routing of `/api` and `/ws` to the API), the API built in release mode, the web built as static files, NATS JetStream with the `mail-service` and `files-service` containers (running but not used yet: until [#281](https://github.com/Clanker-Ratch/amasOn-mono/issues/281) the event bus is in process and the API sends mail and stores documents itself, see [Overall architecture](#overall-architecture)) and the simulator, which only starts when the environment has a `SIMULATOR_TOKEN`. The documents' FTPS server (`api --ftp-service`, explicit FTPS with Caddy's certificate) runs in every environment and shares the documents volume with the API, which stores the files on local disk. Each environment has a name under the team's domain `amas0n.me` (DNS in Cloudflare), with the free DuckDNS and sslip.io names as a fallback. Redsys stays in sandbox.

**Deploy.** GitHub Actions builds the images (ARM64 and AMD64) only when their sources change and publishes them to the GitHub Container Registry (GHCR), then moves the environment's tag. It never connects to the servers: each server checks its tag every 2 minutes, reads its secrets and restarts what changed. Moving `prod` needs the Scrum Master's approval. The deploy workflow runs on every push to `dev` and `main` and does not wait for CI yet, so a red CI still deploys ([#367](https://github.com/Clanker-Ratch/amasOn-mono/issues/367)).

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

**Quality.** Service tests run against in-memory repositories behind a trait, as the mail module does, and against MariaDB once the development tables are reachable. GitHub Actions runs `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` for the Rust workspace, and Prettier, the build and the tests for the web, on every PR; if it fails, it is not merged. The MariaDB integration tests of `permissions` and `user_management` do not run in CI yet ([#367](https://github.com/Clanker-Ratch/amasOn-mono/issues/367)).

## Implementation plan and risks

Three two-day sprints, 5 people, with the final delivery on December 18, 2026. Product Owner: Tore. Scrum Master: jgargal98. The whole team develops. The full backlog is on GitHub, split by milestones.

| Sprint | Dates              | Goal                                                                                                                                                                                                                                                  |
|--------|--------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| 1      | December 11 and 14 | Foundation: Cargo workspace, Docker Compose, MariaDB connection, login, roles and permissions, and test data. An employee logs in on the web with their role, uses internal mail, and the dashboard shows the simulated vans on the map. |
| 2      | December 15 and 16 | Logistics creates a shipment with its QR code, the customer tracks it on the public web without an account, and external mail, documents and the audit log work. |
| 3      | December 17 and 18 | Final demo deployed: confirmed routes and delivery in the driver view. The split into services of ADR 0009 ([#281](https://github.com/Clanker-Ratch/amasOn-mono/issues/281), [#283](https://github.com/Clanker-Ratch/amasOn-mono/issues/283) to [#286](https://github.com/Clanker-Ratch/amasOn-mono/issues/286)) comes after the delivery. |

Payments with Redsys, invoicing, commissions, reports, alerts and everything marked *could* wait in the product backlog: they come back only if a sprint finishes early.

| Risk                                                                    | Effect                                                  | Mitigation                                                                                                               |
|-------------------------------------------------------------------------|---------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------|
| Rust learning curve                                                     | The backend falls behind and blocks the web and the app | First sprint with a complete module template the rest copy; OpenAPI and a fake server so the web and the app do not wait |
| Slow compilation                                                        | Fewer iterations in two-day sprints                     | `cargo check` day to day, build cache in CI, small modules                                                               |
| Load of sprints 2 and 3                                                 | Not everything fits before December 18                  | Re-plan with the real velocity of sprint 1; low-priority issues go first                                                 |
| Shared database server                                                  | Without access to it there is no development or demo    | Check the classroom network before the demo; tests use in-memory repositories                                            |
| Customer ambiguities (migration, automation, delivery note and invoice) | Work that has to be redone                              | The three questions go to the next meeting; the design supports both answers                                             |
| Unknown geographic scope                                                | OSRM and routes sized wrongly                           | Start with Málaga and Andalusia; ask whether there are national or international shipments                               |
| Redsys                                                                  | Complex integration                                     | Sandbox only; a trait with a fake implementation until sprint 3                                                          |
