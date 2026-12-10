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
