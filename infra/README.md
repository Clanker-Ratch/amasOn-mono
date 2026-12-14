# Infrastructure

Two environments on Oracle Cloud Always Free (see [ADR 0006](../docs/adr/0006-deploy-on-oracle-cloud-always-free.md)):

| Environment | Branch | VM | Bucket |
|---|---|---|---|
| dev | `dev` | `amason-dev`, A1 2 OCPU / 12 GB | `amason-dev-documents` |
| prod | `main` | `amason-prod`, A1 2 OCPU / 12 GB | `amason-prod-documents` |

- `terraform/`: network, VMs, buckets. Applied by the **Infrastructure** workflow.
- `deploy/`: the Compose file and Caddyfile each VM runs. Copied by the **Deploy** workflow.

Nothing needs to be installed locally: everything runs in GitHub Actions.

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

### Deploy SSH key

`ssh-keygen -t ed25519 -f amason_deploy -C amason-deploy` (OpenSSH comes with Windows, Linux and macOS).

### GitHub environments

| Environment | Protection | Secrets | Variables |
|---|---|---|---|
| `infra` | Required reviewer | `OCI_PRIVATE_KEY` | `OCI_TENANCY_OCID`, `OCI_USER_OCID`, `OCI_FINGERPRINT`, `OCI_REGION`, `OCI_COMPARTMENT_OCID`, `OCI_NAMESPACE`, `SSH_PUBLIC_KEY` |
| `dev` | Branch `dev` | `SSH_PRIVATE_KEY`, `DATABASE_URL`, `JWT_SECRET`, `SIMULATOR_TOKEN` (optional) | `DEPLOY_HOST` |
| `prod` | Branch `main`, required reviewer | same as `dev` | `DEPLOY_HOST` |

`DATABASE_URL` comes from the database team, one database per environment. `JWT_SECRET` is at least 32 random bytes, different per environment. `SIMULATOR_TOKEN` starts the fleet simulator; issue it on the VM with `docker compose -f docker-compose.prod.yml run --rm api --issue-simulator-token <USER_ID>`.

## Create or change the infrastructure

1. *Actions > Infrastructure > Run workflow*, action `plan`. Check the plan.
2. Run it again with `apply`. The run summary lists each VM's IP and hostname.
3. Put each IP in the `DEPLOY_HOST` variable of its environment, and send them to the database team so they allow the connections.

Sizes stay within Always Free: Terraform rejects a plan that adds up to more than 4 OCPUs, 24 GB of memory or 200 GB of disk. If OCI answers "Out of host capacity", run it again later, or set `availability_domain_index`.

## Deploy

Automatic on every push to `dev` (dev) and to `main` (prod, after approval). It builds the ARM64 images, pushes them to GHCR with the commit SHA as tag, and restarts Compose on the VM. To deploy again without a new commit: *Actions > Deploy > Run workflow* on the branch.

The site is at `https://<ip-with-dashes>.sslip.io`, for example `https://203-0-113-10.sslip.io`.

## On the VM

```sh
ssh -i amason_deploy ubuntu@<ip>
cd /opt/amason
docker compose -f docker-compose.prod.yml ps
docker compose -f docker-compose.prod.yml logs -f api
```
