# Architecture Decision Records (ADR)

Each file documents one architecture decision: its context, the decision, the alternatives that were rejected and its consequences. See [ADR 0001](0001-record-architecture-decisions.md) for why and how we use them.

## Creating an ADR

1. Copy [`template.md`](template.md) as `NNNN-title-in-kebab-case.md`, with the next free number.
2. Open it in a PR with status **Proposed**. The discussion happens in the PR.
3. When the PR is approved, change the status to **Accepted** and add it to the index.

An accepted ADR is not edited to change the decision: a new ADR **supersedes** it, and the old one is marked *Superseded by NNNN*.

## Index

| No. | Title | Status |
|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted |
| [0002](0002-record-the-application-stack.md) | Record the application stack | Accepted |
| [0003](0003-position-websocket-protocol.md) | Position WebSocket protocol | Accepted |
| [0004](0004-api-error-format.md) | API error format | Accepted |
| [0005](0005-domain-event-bus.md) | In-process domain event bus | Superseded by 0009 |
| [0006](0006-deploy-on-oracle-cloud-always-free.md) | Deploy on Oracle Cloud Always Free with Docker Compose | Accepted |
| [0007](0007-environments-mail-and-documents.md) | Environments, table prefix, mail and documents | Accepted |
| [0008](0008-document-storage-over-ftps.md) | Document storage over FTPS | Accepted |
| [0009](0009-event-driven-service-split.md) | Split the API into services connected by events over NATS JetStream | Accepted |
| [0010](0010-browser-and-load-tests.md) | Browser end-to-end tests with Playwright and load tests with k6 | Proposed |
