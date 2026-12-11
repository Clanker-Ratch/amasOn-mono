# amasOn

Monorepo for the amasOn project: web, app, mobile app and an ERP integration.

> **Status:** initial setup. The proposed stack is documented in [ADR 0002](docs/adr/0002-record-the-application-stack.md).

## Repository structure

```
crates/domain/     Shared Rust business types and rules
crates/api/        Rust HTTP API
crates/simulator/  Rust fleet simulator
web/               Management and public web application
android/           Driver application
integrations/      Connections to external systems (ERP)
infra/             Deployment and local services (Docker, ERP configuration)
docs/              Documentation and architecture decisions (docs/adr/)
```

## Start the Rust workspace

Install a stable Rust toolchain with Cargo that supports Rust 2024. From the
repository root, run:

```text
cargo build --workspace
cargo test --workspace
```

MariaDB and Mailpit setup is covered by INF-03. See the
[web](web/README.md) and [Android](android/README.md) directories for their
status.

## Provisional database tables

Until the other team's database arrives, the API uses provisional tables with
the `dev_` prefix, described in [docs/data-model.md](docs/data-model.md).
`db/dev/reset.sql` drops and recreates the tables for users, departments,
roles, permissions and internal mail, and loads one user per department. It
only touches `dev_` tables, so it can be run again at any time:

```text
mariadb -h DB_HOST -u DB_USER -p DB_NAME < db/dev/reset.sql
```

The seed users cannot log in yet: their password hash is a placeholder until
the login (USR-01) exists.

## Run the API

Copy `.env.example` to `.env` and fill in `DATABASE_URL` with the host, port,
database name and credentials provided by the MariaDB server administrator.
Use the `mysql://` scheme, since SQLx uses its MySQL driver for MariaDB.
Set `API_TRACKING_TOKEN` in the same file. Environment variables supplied by
the shell take precedence.

The API connects to MariaDB before opening its HTTP listener.

The API listens on `127.0.0.1:3000` (change it with `API_BIND_ADDR`). For now
it only serves the real-time tracking WebSockets:

- `/ws/posiciones`: the driver app and the simulator send positions.
- `/ws/seguimiento`: the logistics panel receives them as they arrive.

Both expect `{"token": "..."}` as the first message (see
[ADR 0003](docs/adr/0003-position-websocket-protocol.md)). Until the login
exists, the token is the shared value of `API_TRACKING_TOKEN`.

```text
cargo run -p api
```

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
cargo run -p simulator -- --url ws://localhost:3000/ws/posiciones --token <token> --speed 10
```

`--url` and `--token` can also be set with `SIMULATOR_WS_URL` and
`SIMULATOR_TOKEN` (see [.env.example](.env.example)). If the API is not
reachable, the simulator logs the error and retries on the next tick.

## Documentation

- [Contributing](CONTRIBUTING.md): workflow, commits, PRs and code review.
- [AI rules](AGENTS.md): shared instructions for every AI tool.
- [Technical specification](docs/specification.md): requirements, data model, API and plan.
- [Data model](docs/data-model.md): provisional ER model, table by table.
- [Architecture decisions](docs/adr/README.md).
