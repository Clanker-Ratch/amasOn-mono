# amasOn

Monorepo for the amasOn project: web, app, mobile app and an ERP integration.

> **Status:** initial setup. The stack is recorded in [ADR 0002](docs/adr/0002-record-the-application-stack.md).

## Repository structure

```
crates/domain/     Shared Rust business types and rules
crates/api/        Rust HTTP API
crates/simulator/  Rust fleet simulator
web/               Angular application: management web, public web and driver PWA
integrations/      Connections to external systems (ERP)
infra/             Deployment and local services (Docker, ERP configuration)
docs/              Documentation and architecture decisions (docs/adr/)
```

## Start the demo

On Windows, from the repository root:

```text
./scripts/start-demo.ps1
```

It installs what is missing (Node.js and Rust with winget, the web packages
with `npm ci` when the lockfile changed, Mailpit with Docker when Docker is
running) and opens one window per part: the web on http://localhost:4200
always, and the API and the fleet simulator when `.env` exists and
`SIMULATOR_TOKEN` is set in the shell. Rust on Windows also needs the
"Desktop development with C++" workload of Visual Studio Build Tools. Use `-WebOnly` to start only the web,
which is enough for the screens that use sample data. Close a window to stop
that part.

## Start the Rust workspace

Install a stable Rust toolchain with Cargo that supports Rust 2024. From the
repository root, run:

```text
cargo build --workspace
cargo test --workspace
```

The login and internal-mail integration tests are marked `#[ignore]`. CI runs
them against a disposable MariaDB container. To run them locally, start an empty database
named `amason_auth_test` (never the shared server) and run, in PowerShell:

```text
docker run -d --rm --name amason-test-db -p 127.0.0.1:3306:3306 -e MARIADB_DATABASE=amason_auth_test -e MARIADB_USER=amason -e MARIADB_PASSWORD=amason -e MARIADB_RANDOM_ROOT_PASSWORD=1 mariadb:11.8
$env:AUTH_TEST_DATABASE_URL = "mysql://amason:amason@127.0.0.1:3306/amason_auth_test"
cargo test -p api --test credentials -- --ignored
```

To run the authorization and user-management integration tests, create empty
disposable MariaDB databases named `amason_permissions_test` and
`amason_users_test`. Point `PERMISSIONS_TEST_DATABASE_URL` and
`USERS_TEST_DATABASE_URL` at them, then run:

```bash
cargo test -p api --test permissions --test user_management -- --ignored
```

MariaDB and Mailpit setup is covered by INF-03. See the [web](web/README.md)
directory for the Angular application.

Run the shipment integration test against an empty disposable MariaDB database
named `amason_shipments_test` through `SHIPMENTS_TEST_DATABASE_URL`.

```bash
cargo test -p api --test shipments -- --ignored
```

To run the master-data integration test, point `MASTER_TEST_DATABASE_URL` at an
empty disposable MariaDB database named `amason_master_test` and run
`cargo test -p api --test master_data -- --ignored`.

## Run the API

Copy `.env.example` to `.env` and fill in `DATABASE_URL` with the host, port,
database name and credentials provided by the MariaDB server administrator.
Use the `mysql://` scheme, since SQLx uses its MySQL driver for MariaDB.
Set `JWT_SECRET` to a cryptographically random secret of at least 32 bytes
in the same file. Environment variables supplied by
the shell take precedence.

The API connects to MariaDB before opening its HTTP listener.

The API listens on `127.0.0.1:3000` (change it with `API_BIND_ADDR`). For now
it only serves the real-time tracking WebSockets:

- `/ws/positions`: the driver app and the simulator send positions.
- `/ws/tracking`: the logistics panel receives them as they arrive.

Both expect `{"token": "..."}` as the first message (see
[ADR 0003](docs/adr/0003-position-websocket-protocol.md)). Staff use their
access JWT. The simulator JWT is accepted only on `/ws/positions`.

```text
cargo run -p api
```

### Document storage

Set `DOCUMENT_STORAGE_DIR` to a persistent directory writable only by the API
process. The local default is `var/documents`. Keep this directory outside any
web server's published paths. Uploads are limited to 10 MiB per file.

For FTP storage, set `DOCUMENT_STORAGE_BACKEND=ftp` and provide the host,
username and password in the API process configuration. Explicit FTPS uses the
system trust store. Set `DOCUMENT_FTP_TLS_NAME` if the hostname on the server
certificate differs from the internal address. See [the document storage decision](docs/adr/0007-document-storage-over-ftps.md)
and the placeholders in `.env.example`.

To run the document integration test, point `DOCUMENTS_TEST_DATABASE_URL` at an
empty disposable MariaDB database named `amason_documents_test` and run
`cargo test -p api --test documents -- --ignored`.

To exercise the same HTTP workflow against an FTP or FTPS server, set
`DOCUMENTS_TEST_FTP=1` and configure the FTP backend for a dedicated test
server and test database.

### Employee login

Send `email` and `password` as JSON to `POST /api/v1/auth/login`.
The response contains `access_token` (15 minutes), `expires_in` in seconds,
and `refresh_token` (8 hours). Web clients send `"client": "web"` to receive
the refresh token only in an HttpOnly, Secure cookie. Use HTTPS for the web
flow. Android stores the refresh token in encrypted storage.

To obtain another access token, send the refresh cookie or
`{"refresh_token":"..."}` to `POST /api/v1/auth/refresh`. After five failed
password attempts the account is locked for 15 minutes.

## Local mail capture

Run `docker compose up -d --wait` to start Mailpit. Its SMTP port is `1025`
and the inbox is at <http://127.0.0.1:8025>. Override the host ports through
`MAILPIT_SMTP_PORT` and `MAILPIT_UI_PORT` if needed. Run `docker compose down`
to stop it.

## Run the fleet simulator

The simulator drives 10 vans on fixed routes in Málaga and sends one position
per van every 5 seconds. The message format is described in
[ADR 0003](docs/adr/0003-position-websocket-protocol.md).

```text
# Print the positions as JSON lines, without the API
cargo run -p simulator -- --stdout

# Send them to the API WebSocket, 10 times faster than real time
cargo run -p simulator -- --url ws://localhost:3000/ws/positions --speed 10
```

Set `SIMULATOR_WS_URL` to override the default URL and supply
`SIMULATOR_TOKEN` in the simulator process environment. If the API is
unreachable, the simulator retries on the next tick.

The database team must add `service` to `DEV_app_user.type`, create an active
simulator account, grant its role only `tracking.positions.send` in
`DEV_permission` and `DEV_role_permission`, and assign the role in
`DEV_user_role`. The account does not use employee password login.

The API operator can then issue an eight-hour simulator JWT with
`cargo run -p api -- --issue-simulator-token USER_ID`. Store the output in
`SIMULATOR_TOKEN`; only the API process needs `JWT_SECRET`. Disabling the
account blocks new connections and subsequent messages on existing ones.

## Deploy

The dev and prod environments run on Oracle Cloud Always Free and update themselves after every push to `dev` and `main`. See [`infra/README.md`](infra/README.md).

## Documentation

- [Contributing](CONTRIBUTING.md): workflow, commits, PRs and code review.
- [AI rules](AGENTS.md): shared instructions for every AI tool.
- [Technical specification](docs/specification.md): requirements, data model, API and plan.
- [Data model](docs/data-model.md): the database delivered by the database team, table by table.
- [Architecture decisions](docs/adr/README.md).
