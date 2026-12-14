# Infrastructure

Two environments on Oracle Cloud Always Free (see [ADR 0006](../docs/adr/0006-deploy-on-oracle-cloud-always-free.md)):

| Environment | Branch | Image tag | VM | Bucket |
|---|---|---|---|---|
| dev | `dev` | `dev` | `amason-dev`, A1 1 OCPU / 6 GB | `amason-dev-documents` |
| prod | `main` | `prod` | `amason-prod`, A1 1 OCPU / 6 GB (not created yet: add `prod` to `vm_environments`) | `amason-prod-documents` |

- `terraform/`: network, VMs, buckets, vault. Applied by the **Infrastructure** workflow.
- `deploy/`: what each VM runs (Compose file, Caddyfile, `update.sh`), shipped as the `deploy` image.
- `gcp/`: dev on one Google Cloud VM while Oracle has no A1 capacity (see [gcp/README.md](gcp/README.md)).

Nothing needs to be installed locally: Terraform runs in GitHub Actions, and the VMs update themselves.

## How a release reaches a VM

1. A push to `dev` or `main` runs **Deploy**. A newer push to the same branch cancels the running one.
2. Each image (`api`, `simulator`, `web`, `deploy`, ARM64) is tagged `src-<hash of its sources>` (`.github/scripts/image-source-hash.sh`). It is only built when that tag does not exist yet, so a web-only change does not rebuild the Rust images, and a change from a cancelled run is built by the next one.
3. The release job moves the `dev` tag (or `prod`, after approval) to the `src-` images of that commit.
4. Every 2 minutes, each VM pulls `deploy:<its environment>`, reads its secrets from OCI Vault and runs `docker compose pull && up -d`. GitHub never connects to the VMs.

## One-time setup

### Oracle Cloud console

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

### SSH key (optional, for logging in by hand)

`ssh-keygen -t ed25519 -f amason_deploy -C amason-deploy` (OpenSSH comes with Windows, Linux and macOS). Only the `.pub` goes to GitHub; keep the private key on your computer.

Port 22 is closed. To log in, set `admin_ssh_cidrs = ["<your-ip>/32"]` in `terraform/variables.tf` through a PR, apply, and remove it again when done.

### DuckDNS (free hostnames)

1. Sign in at [duckdns.org](https://www.duckdns.org) and create the subdomains `amason-dev` and `amason-prod` (if you pick others, change `duckdns_subdomains` in `terraform/variables.tf` before the first apply).
2. Keep the account token for the vault (see *App secrets*). Each VM points its name at its reserved IP by itself.

### GitHub

| Environment | Protection | Secrets | Variables |
|---|---|---|---|
| `infra` | Required reviewer | `OCI_PRIVATE_KEY` | `OCI_TENANCY_OCID`, `OCI_USER_OCID`, `OCI_FINGERPRINT`, `OCI_REGION`, `OCI_COMPARTMENT_OCID`, `OCI_NAMESPACE`, `SSH_PUBLIC_KEY` |
| `dev` | Branch `dev` | none | none |
| `prod` | Branch `main`, required reviewer | none | none |

After the first Deploy run, make the four packages public (*Packages > amason-mono/&lt;image&gt; > Package settings > Change visibility*): the VMs pull them without credentials.

## Create or change the infrastructure

1. *Actions > Infrastructure > Run workflow*, action `plan`. Check the plan.
2. Run it again with `apply`. The run summary lists each VM's IP and hostname. The IPs are reserved: they stay the same even if a VM is recreated. A first apply can fail with "tag not found" while the new tag propagates: run it again a minute later.
3. Send the IPs to the database team so they allow the connections.

Sizes stay within Always Free: Terraform rejects a plan that adds up to more than 2 OCPUs, 12 GB of memory or 200 GB of disk. If OCI answers "Out of host capacity", `apply` retries by itself every 5 minutes for up to 5 hours; start a new run (*Run workflow*, not *Re-run*, which repeats the old commit) if it gives up.

## App secrets (OCI Vault)

In *Identity & Security > Vault > amason > Secrets > Create secret*, in compartment `amason`, encryption key `amason-secrets`, plain-text template:

| Secret name | Content |
|---|---|
| `amason-dev-database-url` | `DATABASE_URL` of the dev database (from the database team) |
| `amason-dev-jwt-secret` | At least 32 random bytes, for example from `[Convert]::ToBase64String((1..48 \| % { Get-Random -Max 256 }))` in PowerShell |
| `amason-dev-simulator-token` | Optional: starts the fleet simulator |
| `amason-dev-duckdns-token` | DuckDNS account token. Without it, the VM serves `<ip>.sslip.io` |
| `amason-prod-...` | The same four for prod (different values, except the DuckDNS token) |

To change a secret, add a new version of it; the VM uses it on its next check.

## On the VM

```sh
ssh -i amason_deploy ubuntu@<ip>
journalctl -u amason-update -n 50          # last updates and their errors
cd /opt/amason && sudo docker compose -f docker-compose.prod.yml ps
sudo docker compose -f docker-compose.prod.yml logs -f api
```

A simulator token is issued with `sudo docker compose -f docker-compose.prod.yml run --rm api --issue-simulator-token <USER_ID>`.
