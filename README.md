# amasOn

Monorepo for amasOn: a Rust API and fleet simulator, and one Angular application for the management web, the public web and the driver PWA.

- [Technical specification](docs/specification.md): requirements, API and plan.
- [Data model](docs/data-model.md): tables and columns of the shared database.
- [Development](docs/development.md): build, run and test on your computer.
- [Deployment](docs/deployment.md): environments, servers and releases.
- [Architecture decisions](docs/adr/README.md).
- [Web app and brand](web/README.md): colour tokens and logos of amaSón Logistics and amaSón store.
- [Contributing](CONTRIBUTING.md): workflow, commits, PRs and code review.
- [AI rules](AGENTS.md): shared instructions for every AI tool.

### Public shipment tracking

`GET /api/v1/public/tracking/{code}` is available without a token. The response
contains `tracking_code`, `status`, `estimated_delivery`,
`approximate_location` and `history`. The history is oldest first and contains
only `status`, `at` and `location` per entry. Dates use the Madrid offset.
`estimated_delivery`, `approximate_location` and history `location` are `null`
when unavailable. An unknown code returns the shared `404` error.
