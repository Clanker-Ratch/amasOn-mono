# 0004. API error format

- **Status:** Accepted
- **Date:** 2026-12-11
- **Issue:** #17

## Context

The specification asks for one error format for the whole REST API: `{ "codigo": "PERMISO_DENEGADO", "mensaje": "…" }` with the matching HTTP status (400, 401, 403, 404, 409, 422, 500), built from an `AppError` type in `crates/api/src/error.rs`. The internal mail API (COM-01, #17) is the first REST module, and the login (USR-01, #14) needs the same format. `AGENTS.md` requires English everywhere, and ADR 0003 already put the WebSocket field names in English.

## Decision

Every REST error is a JSON object with two fields in English: `code`, a stable upper snake case identifier that clients can rely on (for example `UNKNOWN_RECIPIENT`), and `message`, a text for people that may change. Every module returns `api::error::AppError`, which picks the HTTP status and the body:

| Variant | Status | `code` |
|---|---|---|
| `InvalidRequest` (bad JSON, unknown field, bad path or query parameter) | 400 | `INVALID_REQUEST` |
| `Unauthenticated` | 401 | `UNAUTHENTICATED` |
| `Forbidden` (the caller lacks the permission the route requires) | 403 | `PERMISSION_DENIED` |
| `NotFound` (also when the caller may not see the resource) | 404 | `NOT_FOUND` |
| `Conflict` (the request clashes with the current state; the module chooses the code) | 409 | chosen by the module |
| `Unprocessable` (breaks a business rule; the module chooses the code) | 422 | chosen by the module |
| `Internal` (the detail is logged, never returned) | 500 | `INTERNAL_ERROR` |

The 403 and 409 variants were added by the first issues that needed them (USR-02 and COM-03).

## Alternatives considered

- **Spanish keys, as in the specification (`codigo`, `mensaje`).** Rejected: it breaks the English-only rule, like the WebSocket fields in ADR 0003.
- **403 when the caller may not see a resource.** Rejected for resources that belong to one person, such as a message: a 403 tells the caller the id exists. A 404 gives nothing away.
- **Axum's default plain-text rejections.** Rejected: clients would have to handle two formats.

## Consequences

- Clients handle errors in one way and switch on `code`.
- The specification uses the same English keys.
- Every new module returns `AppError` and documents the `code` values it adds.
