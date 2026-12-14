# 0006. Deploy on Oracle Cloud Always Free with Docker Compose

- **Status:** Proposed
- **Date:** 2026-12-14
- **Issue:** #121

## Context

The project is delivered on Dec 18 running on a real server, and it must cost nothing: no paid cloud resources and no paid domain. The team needs two environments, `dev` (from the `dev` branch) and `prod` (from `main`), and nobody should have to install tools locally to deploy. The specification already plans one small server per environment with Docker Compose and Caddy, and the database is the shared MariaDB server run by another team, so it is not deployed here.

## Decision

Both environments run on **Oracle Cloud Infrastructure Always Free**, one `VM.Standard.A1.Flex` VM each (2 ARM OCPUs and 12 GB, together exactly the free 4 OCPUs and 24 GB), described with **Terraform** in `infra/terraform` and applied from GitHub Actions. Each VM runs **Docker Compose** with Caddy (HTTPS and WebSockets), the API, the web and NATS JetStream, using ARM64 images built in Actions and stored in GHCR. Each environment also gets a private Object Storage bucket.

- **No domain:** the hostname is `<ip-with-dashes>.sslip.io`, which resolves to the VM's IP, so Caddy can get a Let's Encrypt certificate.
- **Free tier guard:** the shape is fixed in the code, and Terraform validation rejects sizes that add up to more than the Always Free limits.
- **State:** in a private, versioned bucket, with Terraform's native `oci` backend (locking included).
- **Secrets:** only in GitHub environments (`infra`, `dev`, `prod`). `prod` and `infra` need approval from the Scrum Master. The deploy writes them to files readable only by the VM user, never into the repository or the images.

## Alternatives considered

- **Kubernetes (k3s on the same VMs).** Gives the same result for four containers per environment, with much more to learn and operate in four days.
- **Other free tiers (Render, Fly.io, Railway, Azure for Students).** Too little memory, sleeping services, or accounts the team could not open. None offers two always-on ARM VMs with 12 GB.
- **OCI Resource Manager instead of Actions.** Keeps state in OCI, but plans are run and reviewed in the OCI console, away from the PRs where the team works.
- **Building images on the VM.** Compiling Rust there takes long and competes with the running app; GHCR and native ARM runners are free for a public repository.

## Consequences

- Deploying is a push to `dev` or a merge to `main`. Changing the infrastructure is a PR plus a manual run of the Infrastructure workflow.
- A1 capacity in a region can run out. Creating a VM can then fail with "Out of host capacity" until it is retried or another availability domain is used.
- Each VM has an ephemeral public IP. It survives reboots but changes if Terraform recreates the VM, and then `DEPLOY_HOST` and the database team's allowlist must be updated.
- NATS JetStream runs but nothing uses it yet: moving the event bus to it replaces ADR 0005 in its own ADR and issue. The same applies to storing documents in the buckets with presigned URLs; until then they stay in a Docker volume on the VM.
- Data that only lives on the VM (documents volume, NATS streams) has no backup yet.
