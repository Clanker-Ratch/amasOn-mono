# End-to-end checklist of the three flows on dev

The three main flows of the [specification](specification.md#how-the-blocks-connect), step by step, with how each step is checked and the result of the last full run on dev (#265). Each step is checked in one of three ways:

- **Dev E2E:** `web/e2e-dev/flows.spec.ts`, run by the *Dev E2E* workflow against `https://dev.amas0n.me` after every dev deploy, every morning and by hand. It uses the real API, the shared database (`dev_` tables) and the real settings, so it finds what the PR checks cannot: a missing setting or a broken deploy.
- **CI:** an integration test of `crates/api/tests` against MariaDB, run on every PR. It covers the steps that cannot run on the shared dev database without leaving work for a person (a delivered parcel, a closed route) or that need a card.
- **Manual:** done by a person on dev.

## How to run it

- In GitHub: *Actions > Dev E2E > Run workflow*. It needs the repository secrets `E2E_ADMIN_EMAIL` and `E2E_ADMIN_PASSWORD`, an administrator account of dev; without them it fails instead of skipping.
- Locally, from `web/`: `E2E_ADMIN_EMAIL=... E2E_ADMIN_PASSWORD=... npx playwright test -c playwright.dev.config.ts`. `E2E_BASE_URL` points it at another environment (default `https://dev.amas0n.me/en/`).

Each run registers a new customer (`e2e.<time>@example.com`) and cancels the parcels it created in its last step, so nobody delivers them.

## Marketplace purchase

| Step | Checked by | Result on December 21, 2026 |
|---|---|---|
| A visitor browses the catalogue without an account | Dev E2E | Passes |
| A customer registers and logs in | Dev E2E | Passes |
| The customer's address is filled in | Dev E2E (through administration until the customer's own form of #516) | Passes |
| The cart becomes a web order with its shipment, trackable by code | Dev E2E | Passes |
| The payment link sends the customer to the Redsys test terminal | Dev E2E | **Fails:** `503 REDSYS_UNAVAILABLE`, the deploy did not configure Redsys (#522, PR #523) |
| Paying with a test card marks the order paid and the shipment `paid` | CI (`payments`, signed notification) and Manual (card on the Redsys page) | CI passes; manual pending #522 |

## Prepaid shipment (Send a parcel)

| Step | Checked by | Result on December 21, 2026 |
|---|---|---|
| Quote by weight and size | Dev E2E | Passes |
| Prepayment with a pickup point, and its payment reaches Redsys | Dev E2E | **Fails:** `503 REDSYS_UNAVAILABLE` (#522) |
| Receipt with the drop-off code once paid | CI (`prepaid`) | Passes |
| The pickup point checks weight and size, recalculates the price and puts the label on | CI (`prepaid`, `pickup_point_receives_prepaid_parcels`) | Passes |

## Logistics

| Step | Checked by | Result on December 21, 2026 |
|---|---|---|
| A paid parcel reaches the warehouse | Dev E2E (status changed by logistics) | Passes |
| Scanning it proposes a vehicle with a driver for today | Dev E2E | **Fails:** no vehicle, nothing creates the day's driver assignments (#526, PR #527) |
| The operator accepts the vehicle | CI (`warehouse`) | Passes |
| The system proposes the routes and the manager confirms them | CI (`routing`) | Passes |
| The driver checks the load and starts the route | CI (`shipments`, `driver_checks_the_load_and_starts_the_route`) | Passes |
| The driver closes the stops in order, scanning each QR code | CI (`shipments`, `driver_closes_the_stops_in_order`) | Passes |
| The pickup point hands a parcel over to the customer | CI (`shipments`, `pickup_point_hands_over_its_parcels`) | Passes |
| A manual order (phone) creates its shipment and emails the invoice | Manual on dev | Passes: order `M-E0EA49DE71424082`, invoice F26-0001 emailed |

## Demo script of the presentation

`web/e2e-dev/demo.spec.ts` follows the demo script of the final presentation (#47) block by block, in the same *Dev E2E* workflow, with two employees, a role, a base, a vehicle and a shared drive of its own that it removes at the end. Block 1 (data model) is a diagram and block 6 (incidents) is optional, so they have no check.

| Block | What is checked |
|---|---|
| 2. Users and roles | The administrator creates a custom role, two employees, and gives the role to one; a failed login is in the log right away |
| 3. CRUD | A base and a minivan of that base; an invalid vehicle type gives `INVALID_VEHICLE_TYPE`; deleting a base with an active vehicle gives `BASE_HAS_VEHICLES`; once the vehicle is decommissioned the base goes. Order origin, destination and counters get their check with #554 |
| 4. FTP | Over FTPS the editor creates a folder, uploads and renames their file, the viewer downloads it with the same content, and the upload is in the log |
| 5. Mail | A message with an attachment reaches the other employee, who opens it with the attachment and deletes it; the mailbox opens over IMAP with the login password; an outside address not on the allowlist is refused |
| 7. Logs | Filtering by person and result separates the failed login from the successes; the CSV and PDF exports of the filter download |

## What must be refused

`web/e2e-dev/refusals.spec.ts` runs in the same *Dev E2E* workflow. Each run creates two employees (a viewer and an editor of a new shared drive), tries what they must not do, checks the refusal and, where the API can tell who it was, the `denied` entry in the audit log, and removes them at the end. It uses `curl` for FTPS and IMAP, so it needs no extra library.

| Refusal | How it is tried | Expected |
|---|---|---|
| An employee reads or exports the audit log | `GET /audit-log` and `/audit-log/export?format=csv` | 403, and two `denied` entries with the method and path |
| A read-only employee deletes someone else's file | `DELETE /documents/{id}` | 403, the file stays, and a `denied` entry |
| Anonymous FTP, and FTP without TLS | `curl ftp://` | Login refused |
| A read-only employee uploads or deletes over FTPS | `curl --upload-file` and `DELE` | 550 to the client, the file stays |
| An editor deletes another person's file over FTPS | `DELE` | 550, and `denied` entries of `document` for both |
| An employee opens another employee's message | `GET` and `DELETE /messages/{id}` | 404 |
| An employee logs in to another employee's mailbox | `curl imaps://` with their own password | Login refused, while the owner's password works |

## Other findings of the run

- A customer who registers has no address and cannot buy until it is filled in (`422 ADDRESS_REQUIRED`): covered by #516.
- The shipment of a manual order stays `registered` until logistics moves it to `paid` and `in_warehouse` by hand, although the order is already `in_logistics`. To confirm with the PO whether it should start in the warehouse.
- Mail on dev works both ways (sent to and answered from Gmail on December 21).
