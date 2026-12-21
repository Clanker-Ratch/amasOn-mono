# Deployment

How amasOn reaches its servers and how to check a deployed version. The
decisions behind it are in [ADR 0006](adr/0006-deploy-on-oracle-cloud-always-free.md)
and [ADR 0007](adr/0007-environments-mail-and-documents.md). How to run it on
your computer is in [development.md](development.md).

| Environment | Branch | Image tag | Where | Address |
|---|---|---|---|---|
| dev | `dev` | `dev` | Google Cloud, VM `amason-dev` (`e2-medium`, `europe-southwest1`), Terraform in `infra/gcp` | `https://dev.amas0n.me` (also `https://amason-dev.duckdns.org`) |
| prod | `main` | `prod` | Google Cloud, VM `amason-prod` (`e2-medium`, `europe-southwest1`), Terraform in `infra/gcp` | `https://amas0n.me` (also `https://amas0n.duckdns.org`) |

The `infra/` folder holds:

- `deploy/`: what each VM runs (Compose file, Caddyfile, `update.sh` for Oracle and `update-gcp.sh` for Google Cloud), shipped as the `deploy` image. `dev.env` and `prod.env` hold the settings of each environment that are not secret, such as `DB_TABLE_PREFIX`.
- `gcp/`: the `dev` and `prod` VMs on Google Cloud.
- `terraform/`: network, VMs, buckets and vault on Oracle Cloud. Oracle has had no free capacity, so no environment runs there for now.

Nothing needs to be installed locally: Terraform runs in GitHub Actions, and
the VMs update themselves. Both environments use the shared MariaDB server;
their tables are told apart by the prefix of ADR 0007.

## How a release reaches a VM

1. On `dev`, **Deploy** runs when **CI** passes on a push, and builds the commit CI tested; a failed or cancelled CI deploys nothing. A push to `main` runs **Deploy** directly (CI does not run on `main`; the `prod` approval is the gate). A newer run on the same branch cancels the running one.
2. Each image (`api`, `simulator`, `mail-service`, `files-service`, `monitoring`, `web`, `deploy`) is built for AMD64 and ARM64 and tagged `src-<hash of its sources>` (`.github/scripts/image-source-hash.sh`). It is only built when that tag does not exist yet, so a web-only change does not rebuild the Rust images, and a change from a cancelled run is built by the next one.
3. The release job moves the `dev` tag (or `prod`, after the Scrum Master's approval) to the `src-` images of that commit.
4. Every 2 minutes, each VM pulls `deploy:<its environment>`, reads its secrets (Secret Manager on Google Cloud, OCI Vault on Oracle) and runs `docker compose pull && up -d`. GitHub never connects to the VMs.

The four packages in GHCR must be public (*Packages > amason-mono/&lt;image&gt; >
Package settings > Change visibility*): the VMs pull them without credentials.

## App secrets

Each environment has the same secrets, named `amason-<env>-<name>`:

| Name | Content |
|---|---|
| `database-url` | `DATABASE_URL` of the shared database: its only account ([Database account](#database-account)) |
| `jwt-secret` | At least 32 random bytes, for example from `[Convert]::ToBase64String((1..48 \| % { Get-Random -Max 256 }))` in PowerShell |
| `duckdns-token` | DuckDNS account token. Without it, the VM serves `<ip-with-dashes>.sslip.io` |
| `cloudflare-token` | Cloudflare API token with Zone:Read and DNS:Edit on the `amas0n.me` zone only. Optional: with it the VM creates its own DNS records |
| `simulator-token` | Optional: the fleet simulator only runs when it has a value |
| `ftp-password` | Not used any more: the old shared FTP account (vsftpd). Employees log in to FTPS with their own user and password (#549) |
| `mail-address` | Optional: the project's Gmail address. Together with `mail-password`, and only where the environment has no own mail server, the API sends the mail the system writes (the invoice of a manual order) through `smtp.gmail.com` (SMTP, port 587, explicit TLS). Employees' mail needs the own mail server (below). Without both, those notices are off. Only `update-gcp.sh` reads it for now |
| `mail-password` | Optional: a Gmail app password (Google account > Security > 2-step verification > App passwords), never the account password. IMAP must be enabled in the Gmail settings |
| `redsys-signing-key` | Optional: the Base64 key of the Redsys terminal in `redsys_terminals` (`infra/gcp/variables.tf`). With both, card payments of the store and of *Send a parcel* work ([Card payments](#card-payments-redsys-sandbox)); without them they answer 503 |

A simulator token is issued on the VM with
`sudo docker compose -f docker-compose.prod.yml run --rm api --issue-simulator-token <USER_ID>`
(see [Fleet simulator](development.md#fleet-simulator) for the account it needs).

### Database account

The shared database has a single account, and the database team cannot create
more. Every service and both environments connect with it, so `database-url`
holds that account's connection and nothing in the deployment asks for another
account. Environments differ only by the table prefix (`DB_TABLE_PREFIX`).

Because of this, the database cannot stop the API from changing the audit log
([#172](https://github.com/Clanker-Ratch/amasOn-mono/issues/172)): the API
only inserts into it by convention and code review. The script
`amason_dev_app_privileges.sql` needs a second account and is not used.

## dev and prod on Google Cloud

Each VM (`vm_environments` in `infra/gcp/variables.tf`, `dev` and `prod`) runs Ubuntu 24.04 with a 30 GB disk and a static IP. Ports 80/443 TCP,
443 UDP and the FTP ports (21 and 30000-30009 TCP) are open; SSH only goes through Google's IAP tunnel. The Terraform
state is in the bucket `<project>-tfstate`.

### One-time setup (Cloud Shell)

GitHub Actions signs in with Workload Identity Federation: no key is created.
The provider only accepts tokens from this repository (by its id, so a rename
does not break it).

```sh
bash <(curl -fsSL https://raw.githubusercontent.com/Clanker-Ratch/amasOn-mono/dev/infra/gcp/setup.sh) <project-id>
```

It asks for the secrets of `dev` and then of `prod`. To ask only for one
environment, add its name: `... setup.sh <project-id> prod`.

[`setup.sh`](../infra/gcp/setup.sh) enables the APIs and creates the state
bucket, the `amason-terraform` account, the trust and the app secrets, asking
for each value with a hidden prompt so they never go through GitHub or a chat.
It is safe to run again: Enter keeps the current value, and the VM picks up a
new one within 2 minutes. At the end it prints `GCP_PROJECT_ID` and
`GCP_PROJECT_NUMBER`: add both as variables in GitHub. They are not secret.

### Create or update

*Actions > Infrastructure > Run workflow*, with `cloud: gcp`, then `plan` or
`apply`. The run summary shows the IP and the hostname.

The VM updates itself: every 2 minutes its updater fetches the `deploy` image
and runs `update-gcp.sh` from it, which also reinstalls the updater and its
timer (`infra/deploy/gcp-vm`) when they change. A change to any file of the
bundle, or to a secret, reaches the VM without anyone logging in.

The image prefix and the DuckDNS name are instance metadata
(`amason-image-prefix`, `amason-duckdns-subdomain`) that `update-gcp.sh` reads on
every run, so changing them in `infra/gcp` and running `apply` updates the VM
in place. If DuckDNS rejects the update, the deploy goes on and the site is
served on its sslip.io name until the next run succeeds.

Only what cloud-init does once on the first boot (installing Docker and gcloud,
`/etc/amason.env`) needs the VM to be recreated. A PR that changes that raises
the revision of `terraform_data.bootstrap` in `infra/gcp/main.tf`, and the next
`apply` recreates the VM (about 5 minutes without service). The IP, the
secrets and the DuckDNS name stay; Caddy requests its certificate again and
documents kept on the local volume are lost.

### Look inside the VM

```sh
gcloud compute ssh amason-<env> --zone europe-southwest1-a --tunnel-through-iap
journalctl -u amason-update -n 50
```

## Own domain (amas0n.me)

Each environment has its own name under `amas0n.me`, set in `domains` of
`infra/gcp/variables.tf` (prod `amas0n.me`, dev `dev.amas0n.me`). The DNS zone
is in Cloudflare (free plan), with the proxy off (grey cloud): Caddy must answer
the Let's Encrypt challenge and see the visitors itself.

- **DNS records.** Two `A` records per environment, with the IP of its VM
  (`terraform output dns_records`, or the run summary of *Infrastructure*):
  prod `@` and `*`, dev `dev` and `*.dev`. The wildcard covers `www` and the
  area hostnames (`gestion.`, `logistics.`, `delivery.`, `tracking.`).
  If the secret `amason-<env>-cloudflare-token` exists, `update-gcp.sh` creates
  and updates them by itself; otherwise create them in the Cloudflare panel.
- **Switch-over.** The VM serves the domain once its DNS points at the VM, and
  makes it the main name (area hostnames and FTPS certificate) once Caddy has a
  valid certificate for it. Until then the DuckDNS and sslip.io names keep
  working, so nothing breaks while the DNS propagates. `www.<domain>` redirects
  to the domain.
- **Token.** Run `infra/gcp/setup.sh` in Cloud Shell and paste the token when it
  asks for `amason-dev-cloudflare-token` and `amason-prod-cloudflare-token`.
  Never put it in the repository or in a chat.
- **Without the domain.** Set its entry of `domains` to `""` and apply: the VM
  goes back to the DuckDNS name.

## Own mail server

One VM runs the mail server ([ADR 0011](adr/0011-own-mail-server.md)): the one
named by `mail_server_env` in `infra/gcp/variables.tf`, `dev` while it is tested.
Its host name is `mail.amas0n.me` (`mail_hostname`) wherever it runs. Each
environment has its own mail domain (`mail_domains`): `amas0n.me` for prod and
`dev.amas0n.me` for dev, because both share the database and so the names. Only
the host VM opens the mail ports; the other one reaches the server over the VPC.

- **One mailbox per employee** (PO, December 21, 2026). An employee or
  administrator whose address in `app_user` is `<name>@amason.com`
  (`mail_internal_domain`) has the mailbox `<name>@amas0n.me` in prod and
  `<name>@dev.amas0n.me` in dev, and sends from it. A department has the mailbox
  of its account in the database (for example `logistica@`). The API creates the
  mailbox the first time it is used, through the server's HTTPS API, with the
  environment's own account (`amason@amas0n.me`, `amason-dev@dev.amas0n.me`),
  which may create, find, read and update accounts. The mailbox's password is
  the employee's login password: the API copies its Argon2id hash every 30
  seconds, and opens the mailbox with an app password of its own that it keeps
  in memory (#551). Employees use any mail client with IMAP 993 and SMTP 465. Mail to an address without a
  mailbox is refused (no catch-all). No message is kept in the database: the
  inbox, Sent, the read state (`\Seen`) and the files are on the server.
- **Reading is immediate.** The API reads the mailbox over IMAP on every request,
  so a message is there as soon as the server delivers it.
- **By hand, once per mail domain:**
  1. In [Resend](https://resend.com), add the domain (`amas0n.me`, `dev.amas0n.me`)
     and add the DNS records it shows (DKIM and return path) in Cloudflare: the
     server does not create them. Mail from a domain that Resend has not verified
     is refused. The free plan allows three domains.
  2. In Secret Manager create `amason-prod-resend-api-key` and
     `amason-dev-resend-api-key` with **the same** API key (permission to send):
     the mailbox passwords are derived from it, so both VMs must hold the same
     value. `cloudflare-token` must exist too.
  3. Apply *Infrastructure* (opens ports 25, 465, 587 and 993 on the host VM).
     The admin and mailbox passwords are made by the VM.
- **DNS records.** Stalwart publishes only its DKIM keys (`v1-*._domainkey` of
  each domain), because it rotates them. The host VM writes the rest for every
  mail domain with `infra/deploy/mail/dns.py`: MX to `mail.amas0n.me`, SPF
  `v=spf1 mx -all`, DMARC, TLS-RPT, and SRV for IMAP (993) and submission (465 and
  587). It also deletes what Stalwart must not publish here: CAA (pinned to
  Stalwart's ACME account, it blocks Caddy's certificates), autoconfig,
  autodiscover, MTA-STS, JMAP, CalDAV, CardDAV and POP3 (services that are not
  exposed). Resend's records are not touched. The script runs again when it or
  the domains change; to run it again by hand, delete `/opt/amason/mail-dns`.
- **DMARC.** It starts at `p=none` with reports to `postmaster@<domain>`, which
  stay in the environment's mailbox (readable over IMAP). Once the reports and a
  real message (headers `dkim=pass` and `spf=pass` aligned with the domain) show
  that Resend's mail passes, change `p=none` to `p=quarantine` in `dns.py` and
  merge it.
- **Security.** Not an open relay: mail for other domains needs a login
  (checked with MXToolbox, `550 5.7.1 Relay not allowed`). Logins are only
  offered over TLS (465 and 993 implicit, 587 STARTTLS); a session is cut after 3
  failed logins and an IP is banned for a day after 10 in an hour. The account
  sends with its own address as envelope sender and the employee's address in
  `From` (only for system notices such as invoices); each employee sends from
  their own mailbox. The container's HTTPS (443) is published as 8443 for the API of the
  other environment, and the firewall opens it only to the project's subnet
  (`amason-mail-api`); the management API on 8080 is never published, and the
  running server has no administrator (below). The firewall opens 80/443 and FTP
  on every VM, the mail ports only on the host VM, and SSH only from IAP with OS
  Login (`enable-oslogin`).
- **Reverse DNS (optional).** Mail leaves through Resend, so the IP's PTR does
  not affect delivery, but MXToolbox warns about it. To set it to
  `mail.amas0n.me`: verify `amas0n.me` in Google Search Console, add the Terraform
  service account as an owner of that property, set `mail_reverse_dns = true`,
  merge and apply.
- **What the server does by itself.** It gets its certificate for
  `mail.amas0n.me` with DNS-01 and creates the account of every environment; the
  API creates the employees' mailboxes.
  Until the first plan has been applied (`/opt/amason/mail-bootstrapped`), the
  API keeps the Gmail secrets.
- **Limits.** Google blocks outgoing ports 25, 465 and 587, so mail to other
  domains goes through Resend (100 a day on the free plan). Receiving works
  directly.
- **Administrator.** The running server has no administrator account and no
  public panel. The plan (`infra/deploy/mail/render-plan.py`) is applied with the
  server in recovery mode (`mail-recovery`, never published), which has the only
  administrator (`STALWART_RECOVERY_ADMIN`, password in
  `/opt/amason/mail-admin-password`) and runs only on the first start and when
  the plan changes, for a few seconds. The server starts again afterwards, which
  also opens any new listener.
- **A failed plan.** It is applied once per try (after waiting for the
  recovery server to be healthy). If the server rejects it, the next try is 10
  minutes later, then doubling up to 6 hours, and the error is in
  `journalctl -u amason-update`. A changed plan is tried at once. The normal
  server keeps running between tries. To try again without waiting, delete
  `/opt/amason/mail-plan-retry` and start `amason-update`. List and set fields in
  the plan are JSON objects (keyed by position, `"0"`, or by value, `true`), not
  arrays.
- **Listeners.** The plan declares every listener: 25 (SMTP), 465 (submission
  over TLS), 587 (submission with STARTTLS, where the API sends), 993 (IMAP over
  TLS), 443 (HTTPS, where the API creates mailboxes) and 8080 (plain HTTP inside
  the container). Stalwart only creates its defaults when it starts normally
  with no listener, and the first start applies the plan in recovery mode, so a
  plan with only 587 would leave the server listening on nothing else.
- **Allowlist (#552).** The plan gives the server one hook per environment
  (`MtaHook`): before accepting each recipient whose domain, or whose sender's
  domain, is that environment's, it asks the environment's API at
  `/api/v1/internal/mail-hook` (`http://api:3000` on the VM that hosts the
  server, `https://<mail domain>` for the other one). Each hook signs with
  HTTP Basic `stalwart:<secret>`, where the secret is an HMAC of the
  environment's name keyed with the Resend key, like the mailbox passwords:
  `update-gcp.sh` writes it to the API as `MAIL_HOOK_SECRET`. If the API does
  not answer, senders get a temporary error and retry, so an environment whose
  API is down (or not deployed yet) holds its incoming mail instead of letting
  it through unchecked; `postmaster` is never checked.
- **Versions.** The server (`stalwartlabs/stalwart:v1.3.1`) and the CLI
  (`stalwartlabs/cli:2.0.2`) are pinned and change together: a CLI that does not
  match the server cannot read its schema and the plan is not applied.
- **Move the server to prod.** Once dev has been promoted to `main` and prod runs
  the same bundle: set `mail_server_env = "prod"`, merge, and run *Infrastructure*
  `apply` for `gcp`. The prod VM opens the ports, starts a new server from scratch
  (first plan, new DKIM keys, a new certificate) and points `mail.amas0n.me` at
  itself; the dev VM stops its server and connects to prod's. Mail stored on the
  old server, which is every employee's mail, is not moved. Check the logs and send a test mail before and after.
- **Without it.** Remove the environment from `mail_domains`: its API goes back
  to the Gmail secrets, which then only send system notices (invoices). Internal
  mail needs the server and answers 503 `MAIL_UNAVAILABLE` without it. The API
  also keeps Gmail until the server answers.

## Reaching dev without the DuckDNS domain

DuckDNS can fail or change, so `update-gcp.sh` makes the same site answer on
three addresses, all served by the edge Caddy (`infra/deploy/Caddyfile`):

| Address | Certificate |
|---|---|
| `https://amason-dev.duckdns.org` | Let's Encrypt, 90 days |
| `https://<ip-with-dashes>.sslip.io` | Let's Encrypt, 90 days. Always on, no account or token |
| `https://<public ip>` | Let's Encrypt IP certificate, short-lived profile (6 days, renewed by Caddy) |

- **No domain and no code change are needed** to use the last two. The API has
  no CORS configuration (the web and the API share an origin behind Caddy) and
  the refresh cookie has no `Domain` attribute, so `Secure; SameSite=Strict`
  works on each host separately. A session started on one host is not shared
  with another.
- **IP certificates** need ports 80 and 443 reachable from the internet (already
  open in `infra/gcp/main.tf`) and Caddy 2.11 or newer. There is no self-signed
  fallback: if Let's Encrypt refuses to issue, `https://<ip>` fails instead of
  showing a certificate warning. Check with `docker compose logs caddy`.
- **FTPS** keeps using the certificate of `SITE_ADDRESS` (the DuckDNS name, or
  the sslip.io name when `duckdns_subdomains` has no entry for the environment). If the DuckDNS domain is
  lost, set its entry of `duckdns_subdomains` to `""` and the FTP server follows the sslip.io
  certificate; FileZilla then connects to `<ip-with-dashes>.sslip.io`.

## One hostname per area

The edge Caddy serves each area of the application on its own hostname. The
names hang from the base host of the environment (`SITE_ADDRESS`, which the
deploy script sets to the DuckDNS name, or to the sslip.io name when DuckDNS is
not available). Nothing is hardcoded: dev and prod use the same Caddyfile and
Compose file.
The update script recreates the `caddy` container when the Caddyfile of a new
bundle differs from the one it started with (`caddyfile-hash` in
`/opt/amason`): Caddy reads it only at start, so a new header or host would
otherwise never reach the server.

| Hostname | Area |
|---|---|
| `<base>` | Marketplace store: the root opens the store in the visitor's language. `/app`, `/driver` and `/track` still work by path |
| `gestion.<base>` | Management web: `/` redirects to `/app/` |
| `logistics.<base>` | Management web at the live map: `/` redirects to `/app/tracking` |
| `delivery.<base>` | Driver PWA: `/` redirects to `/driver` |
| `tracking.<base>` | Public tracking page: `/` redirects to `/track/` |

`conductor.<base>`, `logistica.<base>` and `seguimiento.<base>`, the first names of three of these areas, redirect with 301 to `delivery.<base>`, `logistics.<base>` and `tracking.<base>`.

Behind the edge, the web image ([`web/Caddyfile`](../web/Caddyfile)) serves one
build per language (ADR 0009): every page lives under `/es/` or `/en/`. An
address without the prefix, such as `/app/` or `/track/?code=...`, is
redirected to the visitor's language, keeping the rest of the address: the
`lang` cookie that the language links set wins, then the first language of
`Accept-Language`, then Spanish. So `gestion.<base>` ends at `/es/app/`. The
favicon, logos, fonts and icons also answer without the prefix, because pages
link them by absolute path. `/ngsw.json` answers 404 at the root, so the
service worker that browsers installed before the language builds unregisters
itself.

- **Built from** `AREA_BASE` in `infra/deploy/docker-compose.prod.yml`, which
  takes the value of `SITE_ADDRESS`. For dev that gives
  `gestion.dev.amas0n.me`, and for prod `gestion.amas0n.me`.
- **Every hostname proxies** `/api` and `/ws` to the API, so each one is
  same-origin and needs no CORS. Session cookies are per host: each hostname
  has its own login.
- **Certificates.** DuckDNS and sslip.io resolve any sub-subdomain to the
  registered IP, and Caddy requests one Let's Encrypt certificate per name.
  Check them with `docker compose logs caddy`.

## JetStream event transport

The internal `nats` container has JetStream enabled and keeps its store in
the `nats-data` volume. The API can opt in after the database team applies
scripts 0004 and 0010 and refreshes the account's grants. Set
`NATS_URL=nats://nats:4222` and `NATS_ENV=dev` in the API's effective
environment. Choose `prod` only when it has its own unprefixed database
tables. While both environments share the dev tables, enable only one relay.
Leave `NATS_URL` unset to use the original in-process adapter. Enable `AUTH_JETSTREAM_REGISTRATION=true` only after the database team has applied script 0016 and the API account has read and write access to `auth_registration`. Keep the flag off during the migration. Once enabled, keep the workers running until all pending requests have reached an outcome before switching back.

The relay scans the outbox after startup and marks records only after
JetStream acknowledges them. The alert consumer writes its receipt together
with the alerts and acknowledges after committing. It retries the handler up
to five deliveries and puts an event it cannot handle on
`amason.<env>.dlq.api-alerts.<event>`. Vehicle positions still use the existing
WebSocket routes. No public NATS port is needed.

## Mail and file services

`mail-service` and `files-service` are the second step of
[ADR 0009](adr/0009-event-driven-service-split.md). Each has its own crate,
image and Compose service, no published port and no Caddy route; they sit in
the `services` profile, so a normal deploy does not start them. They read the
same `api.env` as the API (`MAIL_SMTP_*`, `MAIL_IMAP_*`, `DOCUMENT_*`) and
refuse to start on a wrong value. Until their service-specific consumers are
connected they only wait: the API links both crates and keeps sending mail and storing
documents in process. Start them with `docker compose --profile services up -d`
once the packages `mail-service` and `files-service` are public in GHCR.

## Card payments (Redsys sandbox)

The API takes payments only when it has the four Redsys variables, so
`update-gcp.sh` writes them to `api.env` together or not at all:

- `REDSYS_MERCHANT_CODE` and `REDSYS_TERMINAL` come from `redsys_terminals` in
  `infra/gcp/variables.tf`, through the `amason-redsys-terminal` instance
  metadata. dev uses the public Redsys test terminal; prod has none, so it
  takes no payments.
- `REDSYS_SIGNING_KEY` comes from the `amason-<env>-redsys-signing-key` secret.
- `REDSYS_PUBLIC_ORIGIN` is `https://` and the name the site is served on, where
  Redsys sends the customer back and posts its notification.

To turn it on in an environment: give it a terminal in `redsys_terminals`, run
`setup.sh` and paste the key of that terminal for its `redsys-signing-key`
(the key of the public test terminal is on the
[Redsys test page](https://pagosonline.redsys.es/desarrolladores-inicio/integrate-con-nosotros/tarjetas-y-entornos-de-prueba/)),
then *Infrastructure* `plan` and `apply` for `gcp`. Within 2 minutes the API
restarts with payments on. Pay with the test cards of that page: nothing is
charged. Anyone who knows the public key can sign a notification, so the public
terminal is only for dev, never for an environment with real orders.

## Monitoring

`monitoring` is step 5 of [ADR 0009](adr/0009-event-driven-service-split.md)
and runs in every environment. It has no published port and no Caddy route.

- Every 30 seconds it asks `GET /health` of each service in
  `MONITORING_TARGETS` (`update-gcp.sh` lists `api`, plus `auth-service` when
  `amason-auth-split` is not `off`). `/health` answers 200 when the service
  reaches the database. Caddy does not route it, so it is internal only.
- It subscribes to `amason.<env>.>` on NATS and counts the events by type, and
  the dead letters (`dlq.<consumer>.<event>`) apart. It only reads: it has no
  durable consumer and acknowledges nothing.
- It keeps everything in memory, so a restart starts the counters again. The
  API reads `http://monitoring:9100/status` (`MONITORING_URL`) and shows it to
  the administrator under **Administration > Monitoring**.
- A service going down or up, and each dead letter, is also written to its
  log: `docker compose -f docker-compose.prod.yml logs monitoring`.

## Live notifications

The API serves `/ws/notifications` (Caddy already sends `/ws/*` to it). The
management web opens one socket per tab, authenticated as the other sockets
(ADR 0003), and the API pushes `{"type": "alert.created" | "mail.received",
"id": N}` to the user the record belongs to. An alert is pushed after it is
committed; a message sent from the web, once the mail server has put it in the
colleague's inbox. The bell and the inbox reload over REST when one arrives and
whenever the socket reconnects. Mail from mail clients and the Internet reaches
Stalwart without the API, so the open inbox also reloads every 45 seconds.

## Document FTP server

Every environment runs the `ftp` service: the API image started with
`--ftp-service` ([ADR 0012](adr/0012-per-user-ftps-server.md)). Each employee
logs in with their own user name (or email) and password and sees the folders
of Documents with the same permissions as in the web. It shares the
`documents` volume with the API, which keeps the files on local disk.

- **Explicit FTPS only.** It uses the Let's Encrypt certificate that Caddy
  keeps for `SITE_ADDRESS`. Caddy's files are readable only by root, so
  `update-gcp.sh` copies the key and the certificate to `ftp-tls/` on the VM
  for the image's user (65532) on every run. On a new VM the server waits
  until the copy is there. When Caddy renews the certificate the server
  restarts by itself within 5 minutes.
- **Files.** The volume belongs to user 65532. The first run after vsftpd
  hands back the files that vsftpd had taken over, so nothing is lost.
- **Ports.** 21 for control and 30000-30009 for passive data, published by
  Compose and opened by Terraform. Outside clients are sent to the VM's public
  IP (`FTP_PUBLIC_IP`).
- **Connect with FileZilla.** Host `dev.amas0n.me` (or the environment's name),
  port 21, protocol *FTP*, encryption *Require explicit FTP over TLS*, logon
  type *Normal*, the employee's user name and the password of the web.
- **Logs.** `docker compose logs ftp`. Logins, refusals and every file
  operation are also in the audit log with `"channel": "ftp"`.

## prod on Google Cloud

prod is a second VM next to dev, with its own static IP, service account and
`amason-prod-*` secrets (it cannot read dev's). Same code and same updater;
what differs is the `prod` tag it pulls and `infra/deploy/prod.env`, which
must leave `DB_TABLE_PREFIX` empty so the API uses the tables without prefix. It is temporarily
`dev_` for the demo (#212), so prod reads the `dev_` tables: set it back when the `prod` tables exist.

Cost: a second `e2-medium` spends the free-trial credit about twice as fast.
Remove `prod` from `vm_environments` and apply to delete it when it is not
needed; its IP is released with it.

### Deploy to prod

1. Once: run `setup.sh` (see above) and fill the `amason-prod-*` secrets.
   `duckdns-token` must be the token of the DuckDNS account that owns
   `amas0n`.
   `database-url` must point to the shared database with an account that can
   use the tables without prefix. Then *Actions > Infrastructure* with
   `cloud: gcp`, `plan` and `apply`: the run summary shows the IP of prod.
   Send it to the database team so they allow the connection.
2. Merge `dev` into `main`. **Deploy** builds the images and waits for the
   approval of the `prod` environment; once approved it moves the `prod` tag.
   Within 2 minutes the VM pulls it and starts the app at
   `https://amas0n.duckdns.org`.
3. Open the site and log in. If prod is wrong, re-run **Deploy** for the
   previous good commit on `main`: it moves the tag back.

## Oracle Cloud (not used for now)

The Terraform in `infra/terraform` only creates a VM for the environments
listed in `vm_environments`, `dev` by default.

### One-time setup

In the Oracle Cloud console:

1. Compartment `amason`.
2. Group `amason-ci` with the user `amason-ci`, and this policy in the root compartment:
   ```
   Allow group amason-ci to manage all-resources in compartment amason
   Allow group amason-ci to read objectstorage-namespaces in tenancy
   ```
3. An API key for `amason-ci` (*Generate API key pair*), keeping the private key and the fingerprint.
4. Bucket `amason-tfstate` in `amason`: private, with versioning on. It holds the Terraform state.
5. Two dynamic groups (*Identity > Domains > Default > Dynamic groups*), **before the first apply**: the policy Terraform creates refers to them.
   - `amason-dev`: `tag.amason.environment.value = 'dev'`
   - `amason-prod`: `tag.amason.environment.value = 'prod'`

DuckDNS: sign in at [duckdns.org](https://www.duckdns.org) and create the
subdomains `amason-dev` and `amason-prod` (if you pick others, change
`duckdns_subdomains` in `terraform/variables.tf` before the first apply). Each
VM points its name at its reserved IP by itself.

SSH key (optional, for logging in by hand): `ssh-keygen -t ed25519 -f amason_deploy -C amason-deploy`.
Only the `.pub` goes to GitHub. Port 22 is closed: to log in, set
`admin_ssh_cidrs = ["<your-ip>/32"]` in `terraform/variables.tf` through a PR,
apply, and remove it again when done.

GitHub environments:

| Environment | Protection | Secrets | Variables |
|---|---|---|---|
| `infra` | Required reviewer | `OCI_PRIVATE_KEY` | `OCI_TENANCY_OCID`, `OCI_USER_OCID`, `OCI_FINGERPRINT`, `OCI_REGION`, `OCI_COMPARTMENT_OCID`, `OCI_NAMESPACE`, `SSH_PUBLIC_KEY` |
| `dev` | Branch `dev` | none | none |
| `prod` | Branch `main`, required reviewer | none | none |

### Create or change the infrastructure

1. *Actions > Infrastructure > Run workflow*, action `plan`. Check the plan.
2. Run it again with `apply`. The run summary lists each VM's IP and hostname. The IPs are reserved: they stay the same even if a VM is recreated. A first apply can fail with "tag not found" while the new tag propagates: run it again a minute later.
3. Send the IPs to the database team so they allow the connections.

Sizes stay within Always Free: Terraform rejects a plan that adds up to more
than 2 OCPUs, 12 GB of memory or 200 GB of disk. If OCI answers "Out of host
capacity", `apply` retries by itself every 5 minutes for up to 5 hours; start
a new run (*Run workflow*, not *Re-run*, which repeats the old commit) if it
gives up.

### Secrets in OCI Vault

In *Identity & Security > Vault > amason > Secrets > Create secret*, in
compartment `amason`, encryption key `amason-secrets`, plain-text template,
create the secrets of [App secrets](#app-secrets). To change one, add a new
version of it; the VM uses it on its next check.

### On the VM

```sh
ssh -i amason_deploy ubuntu@<ip>
journalctl -u amason-update -n 50          # last updates and their errors
cd /opt/amason && sudo docker compose -f docker-compose.prod.yml ps
sudo docker compose -f docker-compose.prod.yml logs -f api
```

## Rehearse a release locally

From the repository root, build the release API and simulator:

```bash
git rev-parse --short HEAD
cargo build --workspace --release --locked
```

From `web/`, with a Node.js version listed in [development.md](development.md#requirements):

```bash
npm ci
npm test -- --watch=false
npm run build
```

The static output is in `web/dist/amason-web/browser`. Check for `index.html`,
`manifest.webmanifest` and `ngsw.json`.

To exercise the API and simulator in release mode, use a fresh disposable
MariaDB database named `amason_auth_test`. Supply its URL as
`AUTH_TEST_DATABASE_URL` and run:

```bash
cargo test --release -p api --locked --test credentials --test tracking -- --ignored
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
Caddy served the Angular build, `/driver` and the PWA files. A test client
logged in through the API proxy, read its authenticated mail inbox and
received a position through the WebSocket proxy from the release simulator.
The rehearsal used disposable MariaDB and a temporary simulator token. HTTPS
on the demo host and the Angular map's real login remain part of the server
rehearsal.

## Verify the demo host

1. Confirm the hostname from the Infrastructure workflow summary (`dev` is in [dev and prod on Google Cloud](#dev-and-prod-on-google-cloud)).
2. Record the approved commit and check its run in the **Deploy** workflow. Confirm that the VM is serving the expected version before recording test results.
3. Check HTTPS and direct navigation to `/driver`. Verify that the [edge Caddyfile](../infra/deploy/Caddyfile) proxies `/api/` and `/ws/` and that the [web image](../web/Caddyfile) serves `/driver`, the PWA manifest and the service worker. The [Compose configuration](../infra/deploy/docker-compose.prod.yml) keeps document storage persistent and takes API credentials from the host configuration.
4. Verify employee login and refresh over HTTPS. Confirm the simulator account is active and only has `tracking.positions.send`.
5. Run the full shipment flow below with demo records. Keep the build revision, test date, shipment reference and result together.

### Full shipment rehearsal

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
The Angular build still uses a sample employee login and a fixed development
token for the map (#147). A real login and map session must succeed before
recording the browser tracking step as passed. For a failed step, record the
expected and actual result, commit, test environment and owning issue.

### Authentication service cutover

The default is the modular monolith. To enable the split:

1. Apply database scripts `0016_create_auth_registration.sql` and `0017_create_auth_customer_access.sql` after the outbox and receipts scripts. The one shared account already has access to all of them.
2. There is no `auth-database-url` secret: the auth process reuses `database-url`, because there is a single database account. Set the environment entry in the Terraform `auth_split` map to `warmup`. The update script writes a private `auth.env` on the VM. It runs the auth and bridge processes while Caddy still selects the monolith.
3. Check that the auth service starts and finishes loading the access projection. Verify login, customer registration, refresh and user/role reads before setting `auth_split` to `on`. Caddy then routes the same auth, users, roles and departments paths to the auth process.
4. To roll back, first set the environment to `warmup` so traffic returns to the monolith while pending registrations finish. Set it to `off` once they have an outcome. Keep the two tables until rollback verification is complete.

The API supplies access snapshots during the transition because the services that own customer, collaborator and pickup-point data still run there. The snapshots carry only the account ID and access flags. The auth process reads those flags locally and sends account audit events to the bridge. It does not get the API's mail, payment or FTP credentials.
