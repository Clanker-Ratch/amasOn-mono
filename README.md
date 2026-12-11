# amasOn

Monorepo for the amasOn project: web, app, mobile app and an ERP integration.

> **Status:** initial setup. The proposed stack is documented in [ADR 0002](docs/adr/0002-record-the-application-stack.md).

## Repository structure

```
domain/         Shared Rust business types and rules
api/            Rust HTTP API
simulator/      Rust fleet simulator
web/            Management and public web application
android/        Driver application
integrations/   Connections to external systems (ERP)
infra/          Deployment and local services (Docker, ERP configuration)
docs/           Documentation and architecture decisions (docs/adr/)
```

## Check the Rust workspace

Install the stable Rust toolchain with Cargo. From the repository root, run:

```text
cargo build --workspace
cargo test --workspace
```

The API and simulator are compile-only entry points in this issue. MySQL and
Mailpit setup is covered by INF-03. See the [web](web/README.md) and
[Android](android/README.md) directories for their status.

## Documentation

- [Contributing](CONTRIBUTING.md): workflow, commits, PRs and code review.
- [AI rules](AGENTS.md): shared instructions for every AI tool.
- [Architecture decisions](docs/adr/README.md).
