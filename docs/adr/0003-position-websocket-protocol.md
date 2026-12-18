# 0003. Position WebSocket protocol

- **Status:** Accepted
- **Date:** 2026-12-11
- **Issue:** #20, #21, #83, #162, #42

## Context

The driver app and the simulator send vehicle positions to the API over a WebSocket, and the logistics panel receives them (#20, #21). The technical spec defines the message as `{vehiculo, lat, lon, velocidad, fecha}`, sent every 5 seconds, with "the token in the first message". It leaves three things open that every client and the API must agree on:

- The format of the date.
- The language of the JSON field names. The first version of the spec used Spanish, but `AGENTS.md` requires English everywhere.
- The shape of the authentication message.

The spec is still being refined, so this protocol is expected to change. Its types live in `crates/domain` (`domain::tracking`) so a change is made in one place.

## Decision

- **Field names in English.** A position is `{"vehicle", "lat", "lon", "speed", "timestamp"}`. `speed` is in km/h; `lat` and `lon` are WGS 84 decimal degrees.
- **Simulated positions.** A position may carry `"simulated": true`, left out when false. The API sets it for every position that arrives with the simulator's token, whatever the message says, and forwards it to the panel.
- **`timestamp` uses the date format of the specification:** ISO 8601 with seconds precision and the Europe/Madrid offset, for example `"2026-12-11T11:46:00+01:00"` (`+02:00` in summer). The API also accepts any other explicit offset, such as `Z`, and converts it, so a device that sends UTC does not lose positions. A timestamp without an offset is rejected. The format lives in `domain::time`.
- **Routes in English, as in the specification:** `/ws/positions` (in), `/ws/tracking` (out) and `/ws/driver` (out).
- **Authentication:** the first text message on the socket is `{"token": "<jwt>"}`. Every later message is one position. The API closes the connection with code 1008 (policy violation) if the token is missing, invalid or does not arrive within 10 seconds. The token is a JWT issued by the API: staff send their access token from the login (USR-01, #14), and the simulator sends the token of its service account, issued with `cargo run -p api -- --issue-simulator-token USER_ID`. Staff need the `tracking.positions.send` permission on `/ws/positions` or `tracking.view` on `/ws/tracking`. The simulator token is only accepted on `/ws/positions`.
- **Invalid positions are dropped, not fatal.** The API rejects a position that is not valid JSON, has an empty vehicle or one longer than 64 characters, `lat` outside -90..90, `lon` outside -180..180, or a negative `speed`. It logs the reason and keeps the socket open, so one bad reading does not disconnect a van.
- **The panel socket (`/ws/tracking`) sends events tagged with `type`.** A position is the same object with `"type": "position"` added, for example `{"type": "position", "vehicle": "van-1", "lat": 36.72, "lon": -4.42, "speed": 32.5, "timestamp": "2026-12-11T11:46:00+01:00"}`. The tag lets the same socket carry deviation alarms (TRK-02) and status changes later without breaking the panel. The panel authenticates with the same first message and sends nothing else.
- **Deviation alarm (TRK-02).** When a van stays more than the route's threshold away from its route for more than 2 minutes, the panel socket sends once `{"type": "deviation", "vehicle": "van-3", "route_id": 7, "distance_m": 3300, "threshold_m": 2000, "timestamp": "2026-12-11T11:46:00+01:00"}` and the API publishes the `vehicle.deviated` domain event. The vehicle of a position is matched with the `plate_number` of the vehicle that has a confirmed or in-progress route that day (`v_route`), and the route is its `route_geometry`: a GeoJSON `LineString` (`{"coordinates": [[lon, lat], ...]}`) or a plain list of `[lon, lat]` pairs. A van with no route, or an unreadable geometry, raises no alarm.
- **Driver alerts (APP-04): `/ws/driver` (out).** The driver app authenticates with the same first message and needs the `routes.drive` permission; the simulator token is not accepted. Like the panel socket, it sends messages tagged with `type`. When a shipment is cancelled while `out_for_delivery` (the `shipment.cancelled` event with `during_delivery: true`), the socket of the driver whose confirmed or in-progress route of the day has that shipment's stop sends `{"type": "shipment_cancelled", "shipment_id": 42, "qr_code": "AMS-42"}`. A stop moved to another route (`reassigned`) alerts the driver of the other route only. The app shows it full screen with a sound and refuses that QR code from then on. An alert sent while the app is offline is not repeated: on reconnecting the app reads its route again, and the cancelled stop is no longer in it.

## Alternatives considered

- **Spanish field names, as in the spec.** Rejected: it breaks the English-only rule and changing it later means touching the API, the simulator and the driver app.
- **Unix timestamp in seconds or milliseconds.** Rejected: not readable in logs, and the unit is easy to get wrong between Rust and TypeScript.
- **Timestamps in UTC (`Z`).** Used in the first version of this ADR. Replaced by the Madrid offset because the specification fixes that format for every date in the API (#83).
- **Token in the URL query or in a header.** Rejected for now: the spec asks for the first message, query strings end up in access logs, and browsers cannot set headers on a WebSocket.

## Consequences

- The API, the simulator and the driver PWA share one documented format, and the Rust side gets it from `domain::tracking`.
- The specification lists the same English field names (updated in #83).
