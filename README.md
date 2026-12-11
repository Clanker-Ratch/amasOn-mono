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

To start the API, first follow [Local development services](#local-development-services).
Then run:

```text
cargo run -p api
```

The API connects to MySQL before listening on `127.0.0.1:8080`. It prints the
listener address after connecting. `cargo run -p simulator` checks the simulator
entry point, which exits at this stage. See the [web](web/README.md) and
[Android](android/README.md) directories for their status.

## Documentation

- [Contributing](CONTRIBUTING.md): workflow, commits, PRs and code review.
- [AI rules](AGENTS.md): shared instructions for every AI tool.
- [Architecture decisions](docs/adr/README.md).

## Local development services

Start MySQL 8 and Mailpit with `docker compose up -d --wait` from the repository
root. MySQL listens on `127.0.0.1:3306`. Open the Mailpit inbox at
<http://127.0.0.1:8025>; the SMTP port is `1025`.

The default credentials are for local development. Copy `.env.example` to
`.env` for the API, or set `DATABASE_URL` in your shell. If you change the
MySQL settings, keep `DATABASE_URL` in sync. The initial database and user
are created on the first start with an empty volume. Use `docker compose down`
to stop the services and keep the database volume.

### Remote MySQL

To run the API against the shared MySQL server at `82.223.102.153:3306`,
replace the local `DATABASE_URL` in your `.env` or shell with:

```dotenv
DATABASE_URL=mysql://REMOTE_USER:REMOTE_PASSWORD@82.223.102.153:3306/REMOTE_DATABASE
```

Fill in the username, password and database name provided for that server.
URL-encode any reserved characters in the credentials before putting them
in the URL. If you also need the local mail inbox, run
`docker compose up -d mailpit`, then start the API with `cargo run -p api`.
