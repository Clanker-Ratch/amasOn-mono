# Security and load testing

What is tested automatically to check the security and the performance targets
of amaSón, where it runs and the latest results. Unit, integration and browser
tests are in [development.md](development.md); the end-to-end check of the
three business flows on `dev` is [#265](https://github.com/Clanker-Ratch/amasOn-mono/issues/265).

## What runs and when

| Test | Tool | What it checks | When | Where |
|---|---|---|---|---|
| Rust dependencies | `cargo audit` | Known vulnerabilities (RustSec) and yanked crates in `Cargo.lock` | Every PR, every push to `dev`, Mondays | [Security](../.github/workflows/security.yml) |
| npm dependencies | `npm audit` | High and critical advisories in `web/package-lock.json` | Same | Security |
| Static analysis | CodeQL, `security-extended` | Injection, path traversal, unsafe crypto, XSS, workflow injection... in Rust, TypeScript, Python and the workflows | Same | Security; results in the *Security* tab |
| Secrets | gitleaks | Passwords, keys and connection strings in the commits of the PR, or the whole history | Same | Security |
| CSP and build | `.github/scripts/csp-inline-scripts.sh` | Every inline script of the built web is allowed by the CSP of the edge Caddy | Every PR that touches the web or the Caddyfile | [CI](../.github/workflows/ci.yml) |
| Security smoke test | k6, [`security/smoke.js`](../security/smoke.js) | HTTPS redirect and HSTS, CSP and the other browser headers, 401 on protected routes without a token or with forged ones (`alg: none`, wrong key), forged refresh cookie, sockets closing on a forged token, SQL and malformed or oversized input getting a clean 4xx, no CORS for other origins, no `.env` or `.git` served, no stack traces or SQL errors in answers | After every deploy of `dev`, Mondays, by hand | [Security of dev](../.github/workflows/dev-security.yml) |
| Web vulnerability scan | OWASP ZAP baseline | Passive scan of the pages found by its spider and its browser (AJAX) spider | Mondays, by hand | Security of dev |
| Load | k6, [`load/api.js`](../load/api.js) | The performance target of the specification: 95 % of requests under 200 ms, under 1 % errors | Mondays (gentle), by hand (gentle or target) | [Load test of dev](../.github/workflows/load.yml) |

The API integration tests already cover the security rules inside the API
(`hostile_input`, `credentials`, `tracking`, `permissions`...); the tests here
check the deployed whole: proxy, headers, TLS and the API behind them.

The tests against a server only target `dev`: `prod` has no server yet, and
the workflows must never be pointed at a server the team does not own. They
are light: the smoke test makes about 40 requests, ZAP only reads, and the
weekly load run uses 20 customers and 5 employees for one minute.

## Run them

**From GitHub.** *Actions* > the workflow > *Run workflow*. Each run keeps its
reports as artifacts: `security-smoke` (k6 summary), `zap-baseline` (HTML,
JSON and Markdown report) and `load-gentle` or `load-target` (k6 HTML
dashboard and summary). The load run also writes a table in the run summary.

**Locally**, with Docker:

```text
docker run --rm -i -e BASE_URL=https://dev.amas0n.me grafana/k6:2.4.0 run - < security/smoke.js
docker run --rm -v "$PWD/security:/zap/wrk" zaproxy/zap-stable:2.17.1 zap-baseline.py -t https://dev.amas0n.me/es/ -j -c zap-rules.tsv -r zap-report.html
cargo install cargo-audit --locked && cargo audit
cd web && npm audit --audit-level=high
```

The load test is described in [load/README.md](../load/README.md).

**Employees in the load test.** The employee group only runs when the
repository has the `LOAD_EMAIL` and `LOAD_PASSWORD` secrets: a test employee of
`dev`, never a real person, because a wrong password counts towards the lock.

## Accepted findings

A finding is accepted only with a reason, next to it in the repository:

- **Rust advisories** in [`.cargo/audit.toml`](../.cargo/audit.toml). `rsa`,
  `crypto-bigint` and `curve25519-dalek` come from the crypto backend of
  `jsonwebtoken`, but the API only uses HS256, so that code never runs.
  `rustls-webpki` 0.102 comes from `async-nats` 0.46, and NATS is reached
  without TLS inside the Compose network; upgrading it is [#529](https://github.com/Clanker-Ratch/amasOn-mono/issues/529).
- **ZAP findings** in [`security/zap-rules.tsv`](../security/zap-rules.tsv):
  informational alerts and code inside Angular's service worker, and
  `style-src 'unsafe-inline'` in the CSP, which Angular and Leaflet need to
  set styles at runtime. Scripts stay locked: the smoke test fails if
  `script-src` allows inline or remote scripts.

Any other finding fails its workflow.

## Browser security headers

The edge Caddy ([`infra/deploy/Caddyfile`](../infra/deploy/Caddyfile)) adds
them to every answer: `Strict-Transport-Security` (one year, subdomains),
`Content-Security-Policy`, `X-Content-Type-Options: nosniff`,
`X-Frame-Options: DENY`, `Referrer-Policy`, `Permissions-Policy` (only
geolocation, for the driver app) and `Cross-Origin-Opener-Policy`, and removes
`Server`. The CSP only allows scripts from the site itself plus the hash of
the one inline script Angular writes in `index.html`, images from the site and
the OpenStreetMap tiles, and sockets to the same host. A page that sets its own
CSP, such as the Redsys payment page of the API, keeps it.

If an Angular update changes that inline script, CI fails at *Check the inline
scripts against the CSP* with the new hash to put in the Caddyfile.

## Results

First run, December 21, 2026, against `dev` before these headers were
deployed:

| Test | Result |
|---|---|
| `cargo audit` | 8 advisories, all accepted above with their reason; 4 warnings about unmaintained crates (`chrono`, `chrono-tz`, `pin-utils`, `rustls-pemfile`), which do not fail |
| `npm audit` | 0 vulnerabilities |
| gitleaks, whole history (302 commits) | No secrets |
| Security smoke test | 32 of 38 checks passed. The 6 failures were the missing browser headers (HSTS, CSP, nosniff, framing, referrer policy), fixed by the Caddyfile of this change; authentication, sockets, hostile input, CORS and files all passed |
| ZAP baseline | No failures; 9 warnings. The medium ones (no CSP, no anti-clickjacking header) and the low ones (no HSTS, no nosniff) are fixed by the headers. With the new Caddyfile and the same build, the scan only reports the accepted findings |
| Load, gentle (20 customers, 1 min) | Passes: 2,640 requests, p95 145 ms, 0 % errors |
| Load, target (300 customers, 1 min) | **Fails the time target**: 8,010 requests (123/s), p95 3.1 s, median 1.6 s, 0 % errors |

The p95 includes the network between the load generator and the server (about
95 ms). Under the target load the static files still answered in under
100 ms while the API routes that read the database took 0.7–1.4 s, so the
limit is in the API's access to the shared database, not in the server or the
proxy. The configurable connection pool ([#471](https://github.com/Clanker-Ratch/amasOn-mono/issues/471))
is the first thing to measure again with the target profile.
