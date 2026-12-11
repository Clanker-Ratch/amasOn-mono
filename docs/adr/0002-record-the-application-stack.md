# 0002. Record the application stack

- **Status:** Proposed
- **Date:** 2026-12-11
- **Issue:** #5, #9

## Context

The team needs a shared structure for the API, simulator, management and public web, and driver app. A separate team delivers the database model and creation script. INF-01 records the stack specified in the sprint backlog and establishes the workspace layout.

## Decision

Use stable Rust with edition 2024 for the backend and simulator, with Axum for the HTTP API. Organize Rust code into three Cargo workspace members: `crates/domain` for shared business types and rules, `crates/api` for the HTTP service, and `crates/simulator` for the fleet simulator.

Use Angular with TypeScript and Angular CLI for the management and public web application in `web/`. Use Kotlin with Jetpack Compose for the driver app in `android/` and MySQL 8 for persistent data.

## Alternatives considered

- Separate repositories for each application. A single repository keeps the application contracts and database integration in one reviewable history.
- Separate Rust projects for the API and simulator. A Cargo workspace lets both reuse the domain crate and run checks together.

## Consequences

The Rust workspace can be checked before either frontend or the database is available. The application-specific dependencies arrive with the issues that use them. The backend and the database team must agree the schema and MySQL version before integration.
