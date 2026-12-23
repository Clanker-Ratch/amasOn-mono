# Development

How to build, run and test amasOn on your computer. How it is deployed is in [deployment.md](deployment.md).

## Start the demo on Windows

From the repository root:

```text
./scripts/start-demo.ps1
```

It installs what is missing (Node.js and Rust with winget, the web packages
with `npm ci` when the lockfile changed, Mailpit with Docker when Docker is
running) and opens one window per part: the web on http://localhost:4200
always, and the API and the fleet simulator when `.env` exists and
`SIMULATOR_TOKEN` is set in the shell. Rust on Windows also needs the
"Desktop development with C++" workload of Visual Studio Build Tools. Use
`-WebOnly` to start only the web, which is enough for the screens that use
sample data. Close a window to stop that part.

## Rust workspace

Install a stable Rust toolchain with Cargo that supports Rust 2024. From the
repository root:

```text
cargo build --workspace
cargo test --workspace
```

### Integration tests

The tests that need a database are marked `#[ignore]`. CI runs them against a
disposable MariaDB container. To run them locally, start an empty database
(never the shared server), point the matching variable at it and run the test
with `-- --ignored`:

| Test | Variable | Database name |
|---|---|---|
| `credentials` (login, refresh, internal mail, simulator grant) | `AUTH_TEST_DATABASE_URL` | `amason_auth_test` |
| `tracking` (socket authentication and permissions) | `AUTH_TEST_DATABASE_URL` | `amason_auth_test` |
| `permissions` | `PERMISSIONS_TEST_DATABASE_URL` | `amason_permissions_test` |
| `user_management` | `USERS_TEST_DATABASE_URL` | `amason_users_test` |
| `master_data` | `MASTER_TEST_DATABASE_URL` | `amason_master_test` |
| `shipments` | `SHIPMENTS_TEST_DATABASE_URL` | `amason_shipments_test` |
| `documents` | `DOCUMENTS_TEST_DATABASE_URL` | `amason_documents_test` |
| `help_tickets` | `TICKETS_TEST_DATABASE_URL` | `amason_tickets_test` |
| `payments` | `PAYMENTS_TEST_DATABASE_URL` | `amason_payments_test` |
| `prepaid` | `PREPAID_TEST_DATABASE_URL` | `amason_prepaid_test` |
| `orders` | `ORDERS_TEST_DATABASE_URL` | `amason_orders_test` |
| `store_orders` (store checkout) | `STORE_ORDERS_TEST_DATABASE_URL` | `amason_store_orders_test` |
| `payouts` | `PAYOUTS_TEST_DATABASE_URL` | `amason_payouts_test` |
| `geocoding` | `GEOCODING_TEST_DATABASE_URL` | `amason_geocoding_test` |

For example, in PowerShell:

```text
docker run -d --rm --name amason-test-db -p 127.0.0.1:3306:3306 -e MARIADB_DATABASE=amason_auth_test -e MARIADB_USER=amason -e MARIADB_PASSWORD=amason -e MARIADB_RANDOM_ROOT_PASSWORD=1 mariadb:11.8
$env:AUTH_TEST_DATABASE_URL = "mysql://amason:amason@127.0.0.1:3306/amason_auth_test"
cargo test -p api --test credentials -- --ignored
```

### Table ownership

Each service may only use the tables it owns ([ADR
0009](adr/0009-event-driven-service-split.md)). There is one database account for
all of them, so this is a rule of the code and not a database privilege. The grants are listed in the
`service_grant` rows of
[`0011_add_service_database_users.sql`](database/0011_add_service_database_users.sql),
and the CI job "Table ownership" fails if a service crate names (`{prefix}name`)
a table it has no grant for, or writes a table it may only read. The `api`
crate is skipped until it becomes `management-api`. To run it locally, with
Bash (Git Bash on Windows):

```text
.github/scripts/table-ownership.test.sh
.github/scripts/table-ownership.sh
```

If a service needs a table it does not own, get the data from an event. If the
table really moves, change its row in a new numbered script and point the job to it.

## JetStream outbox

For durable customer registration, apply `0016_create_auth_registration.sql` to the disposable database and set `AUTH_JETSTREAM_REGISTRATION=true` along with the JetStream settings below. Without the flag, registration keeps the single-transaction path. When the broker is enabled, changes to access are read from the outbox at startup and applied to access JWTs through JetStream.


Run `docker run --rm -p 127.0.0.1:4222:4222 nats:2.15-alpine -js`
for a local broker. Set `NATS_URL=nats://127.0.0.1:4222` and `NATS_ENV=dev`
to enable the API adapter. The database needs scripts 0004 and 0010.
The integration test creates its own tables in an empty disposable database
called `amason_events_test`. Set `EVENTS_TEST_DATABASE_URL` to that database
and `EVENTS_TEST_NATS_URL` to a separate disposable JetStream instance, then run:

```text
cargo test -p api --locked --lib committed_outbox_survives_restart_and_a_repeated_delivery -- --ignored
```

## Redsys sandbox

Set `REDSYS_MERCHANT_CODE`, `REDSYS_TERMINAL`, `REDSYS_SIGNING_KEY` and
`REDSYS_PUBLIC_ORIGIN` to enable the payment API. The origin is the HTTPS
address Redsys can reach, without a path. A loopback origin is accepted for
local tests that send the notification directly. Use the
[Redsys test terminal and cards](https://pagosonline.redsys.es/desarrolladores-inicio/integrate-con-nosotros/tarjetas-y-entornos-de-prueba/)
with a disposable database. Use private terminal credentials if a test
environment contains shared data.

An authorised employee requests `POST /api/v1/invoices/{id}/payment-link`
for a pending database invoice. Open the returned `url` and continue to the
sandbox checkout. Verify that the corresponding payment is collected only
after Redsys posts a matching signed notification to
`POST /api/v1/payments/redsys/notification`. The invoice status is calculated
by the database view; the manual invoice screen and PDF generation are
independent of this test.

For store checkout, apply the database baseline and scripts through
`0009_link_payments_to_store_orders.sql` in a disposable MariaDB database.
Create a web order with its saved lines for a test customer. Call
`POST /api/v1/store/orders/{id}/payment-link` with that customer's access
token and no request body. Open the returned `url` and complete the sandbox
payment. The signed notification moves the order from `registered` to
`in_logistics` and adds `payment.confirmed` to the outbox in the same
transaction. The checkout must keep the saved lines fixed while the link
is pending. If a valid payment arrives after cancellation or an amount
change, the payment stays recorded and the order does not enter logistics.

## Run the API

Copy `.env.example` to `.env` and fill in `DATABASE_URL` with the host, port,
database name and credentials provided by the database team. Use the
`mysql://` scheme, since SQLx uses its MySQL driver for MariaDB. Set
`JWT_SECRET` to a cryptographically random secret of at least 32 bytes in the
same file. Environment variables supplied by the shell take precedence.

Set `DB_TABLE_PREFIX=dev_` as well. It goes before every table name, because
`dev` and `prod` share one database
([ADR 0007](adr/0007-environments-mail-and-documents.md)). It is empty only in
`prod`, and the API does not start if it is missing. In the code, queries write
`{prefix}app_user` and go through `sql` in `crates/api/src/tables.rs`.

`DB_MAX_CONNECTIONS` is optional: the most connections one API process opens
to MariaDB, 5 when it is not set. A value that is not a whole number greater
than 0 stops the API at startup. The auth service and the FTP server read it
too, and each process has its own pool, so the total must fit in the
`max_connections` of the shared server.

```text
cargo run -p api
```

The API connects to MariaDB before opening its HTTP listener, and listens on
`127.0.0.1:3000` (change it with `API_BIND_ADDR`). It serves the REST API
under `/api/v1` (login, internal mail, master data, shipments, the driver's
route, users, audit and documents) and the real-time tracking WebSockets:

- `/ws/positions`: the driver app and the simulator send positions.
- `/ws/tracking`: the logistics panel receives them as they arrive.
- `/ws/driver`: the driver app receives urgent alerts, such as a parcel of its
  route cancelled during delivery.

All of them expect `{"token": "..."}` as the first message
([ADR 0003](adr/0003-position-websocket-protocol.md)). Staff use their access
JWT and need the `tracking.positions.send` permission on `/ws/positions`,
`tracking.view` on `/ws/tracking` or `routes.drive` on `/ws/driver`. The
simulator JWT is accepted only on `/ws/positions`.

`NOMINATIM_URL` is optional: the geocoding server, such as
`https://nominatim.openstreetmap.org`. With it, the API looks up the
recipient's address of each new shipment after saving it (and the sender's,
when it has a postal code and city), at most one request per second, and stores the coordinates. A lookup that fails is logged and not
retried. Without it, shipments keep no coordinates. `dev` and `prod` set it in
`infra/deploy/dev.env` and `prod.env`.

### Employee login

Send `email` and `password` as JSON to `POST /api/v1/auth/login`. The
response contains `access_token` (15 minutes) and `expires_in` in seconds. By
default the refresh token (8 hours) only comes in an HttpOnly, Secure cookie,
which is what the web and the driver PWA use; use HTTPS for that flow. Scripts
and other clients that are not a browser send `"client": "mobile"` to receive
`refresh_token` in the body instead.

To obtain another access token, send the refresh cookie or
`{"refresh_token":"..."}` to `POST /api/v1/auth/refresh`. After five failed
password attempts the account is locked for 15 minutes.

With the access token as `Authorization: Bearer <token>`:

- `GET /api/v1/auth/me` returns the user and the permission codes their roles grant.
- `POST /api/v1/auth/password` with `current_password` and `new_password`
  (at least 10 characters) changes the user's own password.

`POST /api/v1/auth/logout` deletes the refresh cookie.

### Customer accounts

`POST /api/v1/auth/register` (no login needed) takes `email`, `password`
(at least 10 characters), `name`, `tax_id` and, optionally, `last_name`,
`phone` and `type` (`individual` by default, or `company`). It creates an
`app_user` of type `customer` and its `customer` record, linked through
`customer.user_id`, and answers `201` with the two IDs. A repeated email or
tax ID answers `409 ACCOUNT_ALREADY_EXISTS`; the API never links a new
account to a customer record that already exists.

Customers use the same `login`, `refresh`, `me` and `password` endpoints as
employees. Their tokens carry `account: customer`, `/auth/me` returns
`"type": "customer"` with no permissions, and every employee route answers
`403`. Routes of the customer area take the `CustomerAccess` extractor, which
gives the `customer_id` of the caller and must be the only source of it: a
handler never trusts a customer ID sent by the client. The customer
integration tests need `CUSTOMERS_TEST_DATABASE_URL` and run in CI.

### Document storage

Set `DOCUMENT_STORAGE_DIR` to a persistent directory writable only by the API
process. The local default is `var/documents`. Keep it outside any web
server's published paths. Uploads are limited to 10 MiB per file. Set `DOCUMENT_STORAGE_BACKEND=ftp` to use the document FTP server. Explicit FTPS
verifies the server certificate. Use `DOCUMENT_FTP_TLS_NAME` if the hostname
on the certificate differs from the internal address, and `DOCUMENT_FTP_CA_FILE`
for a private CA's PEM bundle. See [ADR 0008](adr/0008-document-storage-over-ftps.md).

Set `DOCUMENTS_TEST_FTP=1` to run the document integration test against a
dedicated FTPS test server and an empty disposable MariaDB database.

The documents' own FTPS server (#548, [ADR 0012](adr/0012-per-user-ftps-server.md))
is the API binary started with `--ftp-service`, with the same `.env`. It
listens on `FTP_BIND_ADDR` (default `0.0.0.0:21`), with passive ports
`FTP_PASSIVE_PORTS` (default `30000-30009`) announced at `FTP_PASSIVE_HOST`,
and stores files where the API does (`DOCUMENT_STORAGE_DIR`). With
`FTP_TLS_CERT` and `FTP_TLS_KEY` (PEM) it requires explicit TLS; without them it
accepts plain FTP, for local use only:

```text
FTP_BIND_ADDR=127.0.0.1:2121 cargo run -p api -- --ftp-service
curl --user "<user name>:<password>" ftp://127.0.0.1:2121/
```

Its integration test drives it with a real FTP client against an empty
disposable database:

```text
FTP_TEST_DATABASE_URL=mysql://user:password@127.0.0.1:3306/amason_ftp_test cargo test -p api --test ftp_documents -- --ignored
```

## Local mail

Every employee's mail is in their own mailbox on the mail server (Stalwart,
[ADR 0011](adr/0011-own-mail-server.md)); nothing is stored in the database.
Without a mail server (`MAIL_ADMIN_URL` unset) the mail routes answer 503
`MAIL_UNAVAILABLE`. To run one locally, create it with its plan once (the plan
is only accepted in recovery mode), then start it normally:

```text
docker volume create amason-mail
docker network create amason-mail
docker run -d --rm --name amason-mail --network amason-mail -e STALWART_RECOVERY_MODE=1 -e STALWART_RECOVERY_ADMIN=admin:local-admin -v ./infra/deploy/mail/config.json:/etc/stalwart/config.json:ro -v amason-mail:/var/lib/stalwart stalwartlabs/stalwart:v1.3.1
docker run --rm --network amason-mail -e STALWART_URL=http://amason-mail:8080 -e STALWART_USER=admin -e STALWART_PASSWORD=local-admin -v ./infra/deploy/mail:/work:ro stalwartlabs/cli:2.0.2 apply --file /work/local-plan.ndjson
docker stop amason-mail
docker run -d --rm --name amason-mail --hostname localhost -p 127.0.0.1:1993:993 -p 127.0.0.1:1587:587 -p 127.0.0.1:18443:443 -v ./infra/deploy/mail/config.json:/etc/stalwart/config.json:ro -v amason-mail:/var/lib/stalwart stalwartlabs/stalwart:v1.3.1
```

`infra/deploy/mail/local-plan.ndjson` creates the domain `amas0n.localhost` and
the account `amason-local@amas0n.localhost` (password
`local-only-Mailbox-Pass-7f3k`, for this local server only). Then set the
`MAIL_*` variables of the own server in `.env` (see `.env.example`):
`MAIL_IMAP_HOST=localhost`, `MAIL_IMAP_PORT=1993`, `MAIL_SUBMISSION_PORT=1587`,
`MAIL_ADMIN_URL=https://localhost:18443`, that account as
`MAIL_IMAP_USERNAME`/`MAIL_IMAP_PASSWORD` and `MAIL_PUBLIC_DOMAIN=amas0n.localhost`.
The server's certificate is self-signed for
`localhost`: save it with
`openssl s_client -connect 127.0.0.1:1993 < /dev/null | openssl x509 > amason-mail.pem`
and start the API with `SSL_CERT_FILE` pointing to it. Within 30 seconds the API
creates the mailbox of every active employee with their login password, so a
mail client on `localhost:1993` opens it with the same address and password. The local server does
not deliver to other domains: mail to collaborators stays in its queue.

The local plan has no allowlist hook (#552), because the server in Docker
cannot reach an API started on the host: locally the allowlist applies to the
web only. The hook's own tests are in `crates/api/tests/fixtures/mail.rs`.

The test of the mailboxes against that server is ignored by default:

```text
SSL_CERT_FILE=amason-mail.pem MAIL_TEST_HOST=localhost MAIL_TEST_IMAP_PORT=1993 MAIL_TEST_SMTP_PORT=1587 MAIL_TEST_ADMIN_URL=https://localhost:18443 MAIL_TEST_ACCOUNT=amason-local MAIL_TEST_ACCOUNT_PASSWORD=local-only-Mailbox-Pass-7f3k MAIL_TEST_DOMAIN=amas0n.localhost cargo test -p mail-service --test stalwart -- --ignored
```

The mail tests in `crates/api/tests` use mailboxes in memory
(`MemoryMailboxes`) and the disposable database of `AUTH_TEST_DATABASE_URL`.

The mail the system writes, such as the invoice of a manual order, goes
through `MAIL_SMTP_*` and `MAIL_ACCOUNT_ADDRESS`, which point to Mailpit by
default: run `docker compose up -d --wait` to start it. Its SMTP port is `1025`
and the inbox is at <http://127.0.0.1:8025> (override the host ports with
`MAILPIT_SMTP_PORT` and `MAILPIT_UI_PORT`). Run `docker compose down` to stop
it. Without `MAIL_SMTP_HOST`, those notices are off.

## Fleet simulator

The simulator drives vans on fixed routes in Málaga, or on the day's confirmed
routes, and sends one position
per van every 5 seconds, in the format of
[ADR 0003](adr/0003-position-websocket-protocol.md).

```text
# Print the positions as JSON lines, without the API
cargo run -p simulator -- --stdout

# Send them to the API WebSocket, 10 times faster than real time
cargo run -p simulator -- --url ws://localhost:3000/ws/positions --speed 10
```

```text
# Drive today's confirmed routes, read from the API (needs SIMULATOR_TOKEN)
cargo run -p simulator -- --api-url http://localhost:3000 --vehicles 5
```

With `--api-url` (or `SIMULATOR_API_URL`) the vans take the plate of each
confirmed route and follow its path; without it the 10 fixed routes are used.
The simulator stops with an error if the day has no confirmed routes.

`SIMULATOR_WS_URL` overrides the default URL, and the token is read from
`SIMULATOR_TOKEN` in the simulator's environment. If the API is unreachable,
the simulator retries on the next tick.

The simulator needs a service account: an active `app_user` of type `service`.
The database team must create it, grant its role only
`tracking.positions.send` in `permission` and `role_permission`, and assign
the role in `user_role` (in `dev`, the tables carry the prefix of
[ADR 0007](adr/0007-environments-mail-and-documents.md)). The account does
not use employee password login.

The API operator then issues a 30-day simulator JWT with
`cargo run -p api -- --issue-simulator-token USER_ID` and stores the output in
`SIMULATOR_TOKEN`. Only the API process needs `JWT_SECRET`. Disabling the
account blocks new connections and later messages on open ones.

## Web application

One Angular application in `web/` serves the management web (`/app`), the
public web and the driver PWA (`/driver`).

### Requirements

- Node.js `^22.22.3`, `^24.15.0` or `>=26.0.0` (required by Angular 22)
- npm

### Start

From `web/`:

```text
npm ci
npm start
```

Open http://localhost:4200. The dev server forwards `/api` and `/ws` to the
API on `localhost:3000` (`proxy.conf.json`), so [run the API](#run-the-api)
first and log in with an employee of the development database. The menu shows
the sections the user's permissions allow (see the permission catalogue in the
[specification](specification.md#permission-catalogue)). Every section reads
and writes through the API, so it shows only what the database holds. The
access token is kept only in memory: after a reload the web gets a new one
with the refresh cookie.

`npm start` serves the English source texts without a language prefix. The
whole web, management included, is also built in Spanish and Italian (ADR
0009); to work on one of those builds, run `npx ng serve --configuration=es`
(or `--configuration=it`) and open http://localhost:4200/store (the dev server
keeps the base href `/`). Texts are marked with `i18n` in templates and
`$localize` in code. After adding or changing one, run
`npx ng extract-i18n --format=json --output-path /tmp/i18n` and copy the new
ids with their Spanish text into `src/locale/messages.es.json` and with their
Italian text into `src/locale/messages.it.json`: the production build fails
when a translation is missing. A word that needs another translation in
another place, such as "To" in a mail and in a date filter, gets a meaning
(`i18n="mail recipients|"`), which gives it its own id.

The public tracking page is plain HTML, CSS and JavaScript in
`web/public/track/`, with no build step. With `npm start` it opens at
http://localhost:4200/track/ and reads `GET /api/v1/public/tracking/{code}`
from the API; a link such as `/track/?code=AMS-000173` opens one shipment.
Its texts are in `es.json` and `en.json` next to it: the page takes the
language from the `/es/` or `/en/` prefix of the path, then from the `lang`
cookie, then Spanish, so without a prefix the dev server shows it in Spanish.
Its tests run with the rest of the web tests (`npm test`).

### Live map

The map opens `/ws/tracking` with the logged-in user's access token, so the
user needs the `tracking.view` permission. To see vans moving, start the
simulator against the same API as described in [Run the API](#run-the-api).

### Driver app

The service worker that makes the web installable only runs in a production
build, never with `npm start`. Browsers only allow it over HTTPS or on
`localhost`. Build and serve the output locally:

```text
npm run build
npx http-server dist/amason-web/browser/es -p 8080 -c-1 --proxy http://localhost:8080?
```

The build has one folder per language with base href `/es/` or `/en/`, so
this serves the Spanish folder alone: open http://localhost:8080/driver and
install the app from the browser menu. To try the language prefixes and
redirects as deployed, serve `dist/amason-web/browser` with the web image's
`Caddyfile` instead (for example with Docker and the `caddy:2.11-alpine`
image, mounting the folder at `/srv`).
In the browser's developer tools, **Application** shows the manifest and the
service worker. The `--proxy` option sends every page to `index.html`, as the
server does. This static server does not forward `/api` to the API, so the
login only works in `npm start` or in the deployed `dev` environment
(`https://dev.amas0n.me/driver`).

The service worker caches the whole web, the management pages too. After a
new version is deployed, the next page load downloads it and the one after
that uses it.

The public tracking page (`web/public/track/`, PUB-01) is plain HTML outside
Angular. `navigationUrls` in `web/ngsw-config.json` leaves `/track` out, so
the service worker never answers it with the Angular app, and
`web/Caddyfile` sends `/es/track` to `/es/track/` (the same in English). The
patterns are relative to the service worker's scope, `/es/` or `/en/`.

### Add a section to the management web

Add one entry to `SECTIONS` in `web/src/app/management/sections.ts` with its
path, menu label, required permission and page component. The menu and the
route come from that entry, so removing it removes the section.

### End-to-end and load tests

The browser tests ([ADR 0010](adr/0010-browser-and-load-tests.md)) are in
`web/e2e/` and use Playwright with Chromium. They start `npm start` themselves,
answer the API from the test and need no database. From `web/`:

```text
npx playwright install chromium
npm run e2e
```

A request the test did not plan for answers 500, so a new API call fails the
test until it is mocked. The load tests (k6) are in `load/`; see
[load/README.md](../load/README.md). The security tests and the automated
load runs against `dev` are described in [testing.md](testing.md).

The three main flows are also checked against the deployed dev environment,
with the real API and database, by `web/e2e-dev/` (*Dev E2E* workflow, after
each dev deploy). What each step checks, and the last results, are in
[e2e-checklist.md](e2e-checklist.md). From `web/`:

```text
E2E_ADMIN_EMAIL=... E2E_ADMIN_PASSWORD=... npx playwright test -c playwright.dev.config.ts
```

### Test and build

```text
npm test -- --watch=false
npm run build
```

The tests run with Vitest through the Angular CLI. The build output goes to
`web/dist/amason-web/`.
