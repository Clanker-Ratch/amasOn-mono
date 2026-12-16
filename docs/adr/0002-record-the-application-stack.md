# 0002. Record the application stack

- **Status:** Accepted
- **Date:** 2026-12-14
- **Issue:** #5, #9, #68

## Context

The team needs a shared structure for the API, the simulator, the management and public web, and the driver app. A separate team delivers the database: a shared MariaDB server that both environments use, with the tables of `dev` named with the `dev_` prefix (see [ADR 0007](0007-environments-mail-and-documents.md) and [`data-model.md`](../data-model.md)). The project is delivered on December 18, 2026, so five people have to finish one backend and every client in five working days. The client asked for a web and a mobile version, and for the cheapest option.

## Decision

Use stable Rust with edition 2024 for the backend and the simulator, with Axum for the HTTP API. Organize Rust code into three Cargo workspace members: `crates/domain` for shared business types and rules, `crates/api` for the HTTP service, and `crates/simulator` for the fleet simulator.

Use one Angular application with TypeScript and Angular CLI in `web/` for every client: the management web, the public web and the driver app. The driver app is a progressive web app (PWA): it is installed from the browser, works through a service worker, and uses the browser's geolocation, camera and touch screen for GPS positions, QR scanning and the signature.

Use MariaDB for persistent data. The API reaches it with SQLx through its MySQL driver, and it is the only component that connects to the database.

## Alternatives considered

- **Separate repositories for each application.** A single repository keeps the application contracts and database integration in one reviewable history.
- **Separate Rust projects for the API and simulator.** A Cargo workspace lets both reuse the domain crate and run checks together.
- **Native Android app in Kotlin with Jetpack Compose.** It is what the DAM course covers and gives full access to the device, but it is a second client codebase to build, test and keep in step with the API in five days. The PWA reuses the Angular components, the API client and the login, and the browser already gives the driver what the app needs: GPS, camera and a touch screen.
- **PostgreSQL on Supabase** (#76). Not used: the database team delivers a MariaDB server (#77).

## Consequences

- The Rust workspace can be checked before either the web or the database is available.
- One web build serves every client, so the driver app shares components, the API client and the login with the management web.
- The driver app has the limits of a web app: the browser only allows GPS and the camera over HTTPS, and it does not send positions while the app is closed or in the background, so drivers keep it open during the route.
- There is no `android/` folder.
- The backend and the database team agree the schema in `docs/data-model.md` before integration.
