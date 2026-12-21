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

## Other findings of the run

- A customer who registers has no address and cannot buy until it is filled in (`422 ADDRESS_REQUIRED`): covered by #516.
- The shipment of a manual order stays `registered` until logistics moves it to `paid` and `in_warehouse` by hand, although the order is already `in_logistics`. To confirm with the PO whether it should start in the warehouse.
- Mail on dev works both ways (sent to and answered from Gmail on December 21).
