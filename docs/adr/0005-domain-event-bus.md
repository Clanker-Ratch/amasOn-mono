# 0005. In-process domain event bus

- **Status:** Superseded by [0009](0009-event-driven-service-split.md)
- **Date:** 2026-12-14
- **Issue:** #88

## Context

Several requirements react to something that happens in another module: a breakdown starts the automatic rescue, a cancellation during delivery alerts the driver, the logistics panel shows status changes live, every change must be traceable, and management wants a daily summary of what happened. If each module called the others directly, shipments would depend on routes, tracking, alerts and audit, and every new reaction would change the module that causes it. The system is one Rust service (ADR 0002) for about 50 users, built in five days.

## Decision

Modules communicate through domain events on an in-process bus: a Tokio `broadcast` channel kept in `AppState` (`api::events::EventBus`). A module publishes an event once something has happened, and any module subscribes to the events it needs. The events and their wire format are defined once in `domain::events`, and the catalog in `docs/specification.md` lists each one with who publishes it and who listens. A recorder subscribes to every event and appends it to the event log: in memory for now, and in the `event` table once the database team adds it (EVT-02).

## Alternatives considered

- **Direct calls between modules.** The simplest for the first reaction, but it ties shipments, routes, tracking and audit together, and each new listener changes the publisher.
- **A message broker (NATS, RabbitMQ or Redis Streams).** Durable delivery between separate services, but one more service to run and deploy for a system that is a single process. If the API is ever split, a broker can replace the bus without changing publishers or listeners.
- **Store events first and let listeners read the table (outbox).** Delivery survives a restart, but every reaction waits for a database poll, and the database tables are not ready yet.

## Consequences

- A publisher does not know who listens. Adding a reaction, such as an alert, the rescue or a panel message, does not touch it.
- Delivery is in memory. A listener that falls more than 1,024 events behind loses the oldest ones and is told how many, and nothing is delivered while the API is down. State that must not be lost, such as a shipment's status, is written by the request that changes it; the event only reports the change.
- Vehicle positions are not events. They keep their own channel to `/ws/tracking` (ADR 0003): one position per van every 5 seconds would flood the log.
- Each listener runs in its own Tokio task, so a slow listener does not slow down the request that published.
- The event log is a business history. AUD-01 decides whether the audit query reads it, the `audit_log` table or both.
