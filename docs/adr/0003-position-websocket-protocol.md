# 0003. Position WebSocket protocol

- **Status:** Proposed
- **Date:** 2026-12-11
- **Issue:** #20

## Context

The driver app and the simulator send vehicle positions to the API over a WebSocket, and the logistics panel receives them (#20, #21). The technical spec defines the message as `{vehiculo, lat, lon, velocidad, fecha}`, sent every 5 seconds, with "the token in the first message". It leaves three things open that every client and the API must agree on:

- The format of the date.
- The language of the JSON field names. The spec uses Spanish, but `AGENTS.md` requires English everywhere.
- The shape of the authentication message.

The spec is still being refined, so this protocol is expected to change. Its types live in `crates/domain` (`domain::tracking`) so a change is made in one place.

## Decision

- **Field names in English.** A position is `{"vehicle", "lat", "lon", "speed", "timestamp"}`. `speed` is in km/h; `lat` and `lon` are WGS 84 decimal degrees.
- **`timestamp` is an RFC 3339 string in UTC**, for example `"2026-12-11T10:46:00Z"`.
- **Authentication:** the first text message on the socket is `{"token": "<jwt>"}`. Every later message is one position. The API closes the connection if the token is missing or invalid.

## Alternatives considered

- **Spanish field names, as in the spec.** Rejected: it breaks the English-only rule and changing it later means touching the API, the simulator and the Android app.
- **Unix timestamp in seconds or milliseconds.** Rejected: not readable in logs, and the unit is easy to get wrong between Rust and Kotlin.
- **Token in the URL query or in a header.** Rejected for now: the spec asks for the first message, query strings end up in access logs, and browsers cannot set headers on a WebSocket.

## Consequences

- The API, the simulator and the Android app share one documented format, and the Rust side gets it from `domain::tracking`.
- The spec document must be updated to the English field names.
- Still open: who issues the simulator token (a service account or a development token). It is decided with the login (USR-01, #14).
