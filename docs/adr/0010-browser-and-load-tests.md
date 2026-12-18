# 0010. Browser end-to-end tests with Playwright and load tests with k6

- **Status:** Proposed
- **Date:** 2026-12-18
- **Issue:** #460

## Context

The tests of the repository are unit tests (Rust and Vitest) and API integration tests on MariaDB. Nothing drives the web in a real browser, and nothing checks the performance targets of the specification (95 % of the requests under 200 ms with 50 employees and 300 customers; 1000 sockets with positions under 2 s). A failure that only shows in a browser, such as a guard, a redirect, the session or a service worker, reaches `dev` unnoticed.

## Decision

- Browser tests use **Playwright** (`@playwright/test`, a dev dependency of `web/`, Chromium only). The first set runs against `ng serve` with the API answered by the test itself, so it needs no database and runs on every web change in the CI. Tests that use the real API and the test database come next, in the same folder.
- Load tests use **k6**, as scripts in `load/`. They are not part of the CI of each PR: they are run by hand or on a schedule against `dev`.

## Alternatives considered

- **Cypress**: heavier, runs inside the browser and handles several tabs and WebSockets worse, which the driver app and the live map need.
- **Vitest browser mode**: good for components, which we already test in jsdom, but it does not drive the whole application with its router, service worker and cookies.
- **Gatling or JMeter**: more setup, a JVM, and scripts that are not code we read in a PR.
- **A load test written in Rust**: one more crate to keep, and none of the reports, thresholds and virtual-user model k6 already has.

## Consequences

- One new dev dependency in `web/package.json` and the Chromium download in the CI (about a minute).
- A browser test must mock the whole API: an unexpected request answers 500, so a new call shows up as a failure.
- The k6 scripts need Docker or the k6 binary and a running API; they are documented in `load/README.md`.
