# Demo deployment

## Build and rehearse locally

From the repository root, build the release API and simulator.

```bash
git rev-parse --short HEAD
cargo build --workspace --release --locked
```

From `web/`, use a Node.js version listed in the [web README](../web/README.md).

```bash
npm ci
npm test -- --watch=false
npm run build
```

The static output is in `web/dist/amason-web/browser`. Check for `index.html`,
`manifest.webmanifest` and `ngsw.json`. On Windows, the existing
[`scripts/start-demo.ps1`](../scripts/start-demo.ps1) runs a development preview.

To exercise the API and simulator in release mode, use a fresh disposable
MariaDB database named `amason_auth_test`. Supply its URL as
`AUTH_TEST_DATABASE_URL` and run the following from the repository root.

```bash
cargo test --release -p api --locked --test credentials -- --ignored
cargo test --release -p api --locked --test tracking
cargo test --release -p simulator --locked --test websocket
```

The credentials test covers login, refresh, authenticated internal mail and
the simulator's grant. The socket tests exercise delivery of positions to the
tracking client. These checks cover the API and simulator independently of
the Angular UI.

The local rehearsal on 2026-12-14 started on `0c44a6e`. The release API started
on a disposable MariaDB instance. A protected mail request returned `401` and
a malformed login returned `400`. The Angular production build generated the
PWA artifacts and all 91 web tests passed. After documents merged, the release
build and the authentication, documents, tracking and simulator tests passed
again on `8ea8a91`. The Angular source was identical at both commits.

A second rehearsal used a local Caddy proxy over HTTP on the loopback interface.
Caddy served the Angular build, `/driver` and the PWA files. A
test client logged in through the API proxy, read its authenticated mail
inbox and received a position through the WebSocket proxy from the release
simulator. The rehearsal used disposable MariaDB and a temporary simulator
token. HTTPS on the demo host and the Angular map's real login remain part
of the server rehearsal.

## Verify the demo host

1. Confirm the demo hostname from the Infrastructure workflow summary.
   See the [dev VM guide](../infra/gcp/README.md) for the current environment
   and access instructions.
2. Record the approved commit and check its run in the **Deploy** workflow.
   The workflow publishes the images and the VM pulls them using the existing
   [deployment setup](../infra/README.md#how-a-release-reaches-a-vm). Confirm
   that the VM is serving the expected version before recording test results.
3. Check HTTPS and direct navigation to `/driver`. Verify that the [edge
   Caddyfile](../infra/deploy/Caddyfile) proxies `/api/` and `/ws/` and that the
   [web image](../web/Caddyfile) serves `/driver`, the PWA manifest and service
   worker. The existing [Compose configuration](../infra/deploy/docker-compose.prod.yml)
   keeps document storage persistent and takes API credentials from the host
   configuration.
4. Verify employee login and refresh over HTTPS. Confirm the simulator
   account is active and only has `tracking.positions.send`. Follow the
   [simulator setup](../README.md#run-the-fleet-simulator) to issue its token.
5. Run the full shipment flow below with demo records. Keep the build
   revision, test date, shipment reference and result together.

## Full shipment rehearsal

| Step | Expected result |
|---|---|
| Create a shipment | The API saves the shipment and produces its tracking code and QR. |
| Propose and confirm a route | Logistics confirms the route and the driver can see the shipment on it. |
| Deliver from the driver PWA | The delivery is recorded with its proof and the shipment becomes delivered. |
| Verify tracking | An authorized employee sees live positions and the public tracking shows the resulting shipment status. |

The shipment, route and delivery steps depend on
[#32](https://github.com/Clanker-Ratch/amasOn-mono/issues/32),
[#39](https://github.com/Clanker-Ratch/amasOn-mono/issues/39) and
[#41](https://github.com/Clanker-Ratch/amasOn-mono/issues/41).
The current Angular build uses a mock employee login and a fixed development
token for the map. A real login and map session must succeed before recording
the browser tracking step as passed. For a failed step, record the expected
and actual result, commit, test environment and owning issue.
