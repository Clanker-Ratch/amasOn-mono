# amasOn

Monorepo for the amasOn project: web, app, mobile app and an ERP integration.

> **Status:** initial setup. The stack is still to be decided (ADR 0002).

## Planned structure

```
apps/           Deployable applications (web, app, mobile, API)
packages/       Code shared between apps (types, API client, UI, config)
integrations/   Connections to external systems (ERP)
infra/          Deployment and local services (Docker, ERP configuration)
docs/           Documentation and architecture decisions (docs/adr/)
```

## Documentation

- [Contributing](CONTRIBUTING.md): workflow, commits, PRs and code review.
- [AI rules](AGENTS.md): shared instructions for every AI tool.
- [Architecture decisions](docs/adr/README.md).

## Local development services

Start MySQL 8 and Mailpit with `docker compose up -d --wait` from the repository
root. MySQL listens on `127.0.0.1:3306`. Open the Mailpit inbox at
<http://127.0.0.1:8025>; the SMTP port is `1025`.

The default credentials are for local development. Copy `.env.example` to
`.env` only if you need to override the defaults, and update `DATABASE_URL`
to match your MySQL settings. The initial database and user are created on the
first start with an empty volume. Use `docker compose down` to stop the services
and keep the database volume.
