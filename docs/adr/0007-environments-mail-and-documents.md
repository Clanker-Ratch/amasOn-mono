# 0007. Environments, table prefix, mail and documents

- **Status:** Accepted
- **Date:** 2026-12-15
- **Issue:** #162

## Context

[ADR 0006](0006-deploy-on-oracle-cloud-always-free.md) planned both environments on Oracle Cloud Always Free, but the Madrid region had no free ARM capacity when `dev` was needed. Since then the team has also decided four things that the specification already describes and no ADR recorded:

- `dev` and `prod` share one MariaDB server and one database run by the database team, so their tables need different names.
- External mail must work without a paid domain.
- The teacher requires documents to be stored on a real FTP server.
- Each of these choices affects the API, the deployment and every developer's local setup, so the AI tools must find them in the repository.

## Decision

- **`dev` runs on Google Cloud.** One `e2-medium` VM (2 vCPU, 4 GB) in `europe-southwest1`, paid by the free trial credit, described with Terraform in `infra/gcp` and with its secrets in Google Secret Manager. It runs the same Compose file and the same pull-based deploy as ADR 0006, at `amason-dev.duckdns.org`. `prod` stays planned on Oracle Cloud Always Free (ADR 0006).
- **Table prefix by environment.** In the shared database the tables of `dev` carry the lowercase `dev_` prefix (`dev_shipment`) and the tables of `prod` have no prefix (`shipment`). The rest of the name is the one in [`data-model.md`](../data-model.md).
- **External mail through the project's Gmail account.** The API sends over SMTP with `lettre` and reads replies over IMAP, with an app password stored as a secret of each environment. Local development sends to Mailpit.
- **Documents on an FTP server.** It runs as one more container in each environment's Compose. The API reads and writes documents through a storage trait, so tests use a fake implementation, and users only download them through the API, which checks the folder permission.

## Alternatives considered

- **Keep retrying Oracle for `dev`.** Capacity did not appear for hours and the team needed a running environment. Pay As You Go improves the odds but needs a card on the account.
- **A second database or schema for `prod`.** It needs no prefix, but the database team runs one database for both environments.
- **Uppercase `DEV_` prefix**, as the API uses today. Rejected: the rest of the names are lowercase, and MariaDB on Linux treats `DEV_` and `dev_` as different tables, so one spelling has to win.
- **Free sending services (Resend, Brevo).** They need a domain of our own to send to any address, and the project has none.
- **Object Storage with presigned URLs** (the buckets of ADR 0006). Simpler for the API, but it is not the FTP server the teacher asks for.

## Consequences

- `dev` costs trial credit, not money, until the credit ends. Moving it back to Oracle is adding it to `vm_environments` in `infra/terraform`.
- The API and the database still use the uppercase `DEV_` names. Moving to `dev_` and to unprefixed `prod` tables needs a configurable prefix in the API and the tables renamed by the database team, in their own issue. Until then `prod` cannot start.
- Gmail limits sending to about 500 messages a day, enough for a demo.
- The FTP server needs its control and passive ports open in the firewall of each environment. Whether it uses FTPS (FTP over TLS) or plain FTP is still to decide. Until it is built, documents stay in a Docker volume (`DOCUMENT_STORAGE_DIR`).
