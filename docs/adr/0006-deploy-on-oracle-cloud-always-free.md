# 0006. Deploy on Oracle Cloud Always Free with Docker Compose

- **Status:** Proposed
- **Date:** 2026-12-14
- **Issue:** #121, #123, #127, #133, #137

## Context

The project is delivered on Dec 18 running on a real server, and it must cost nothing: no paid cloud resources and no paid domain. The team needs two environments, `dev` (from the `dev` branch) and `prod` (from `main`), and nobody should have to install tools locally to deploy. The specification already plans one small server per environment with Docker Compose and Caddy, and the database is the shared MariaDB server run by another team, so it is not deployed here.

## Decision

Both environments run on **Oracle Cloud Infrastructure Always Free**, one `VM.Standard.E2.1.Micro` VM each (x86, 1/8 OCPU that can burst, 1 GB of RAM plus 2 GB of swap; Always Free includes two). The ARM `VM.Standard.A1.Flex` shape was the first choice, but eu-madrid-1 had no A1 capacity for hours, described with **Terraform** in `infra/terraform` and applied from GitHub Actions. Each VM runs **Docker Compose** with Caddy (HTTPS and WebSockets), the API, the web and NATS JetStream, using amd64 and arm64 images built in Actions and stored in GHCR. Each environment also gets a private Object Storage bucket.

- **No paid domain:** each environment has a free DuckDNS name (`amason-dev.duckdns.org`, `amason-prod.duckdns.org`) that the VM points at its own IP, and Caddy gets a Let's Encrypt certificate for it. Without a DuckDNS token, it falls back to `<ip-with-dashes>.sslip.io`.
- **Network:** one VCN with a public subnet; only 80 and 443 are open. SSH is closed unless an admin CIDR is added for a while. Each VM has a reserved public IP, so its address survives recreating the VM.
- **Free tier guard:** the shape is fixed in the code, and Terraform validation rejects sizes that add up to more than the Always Free limits.
- **State:** in a private, versioned bucket, with Terraform's native `oci` backend (locking included).
- **Pull-based deploy:** Actions builds the images and moves the `dev` or `prod` tag; it never connects to the VMs. Each VM checks its tag every 2 minutes and restarts what changed. Moving `prod` needs the Scrum Master's approval.
- **Secrets:** the app secrets are typed in an OCI Vault (DEFAULT vault, software key, both Always Free) and never pass through GitHub. Each VM reads only its own environment's with its instance principal (dynamic group matched by a tag). GitHub only keeps the OCI API key of the Terraform user, in the `infra` environment, which needs approval.

## Alternatives considered

- **Kubernetes (k3s on the same VMs).** Gives the same result for four containers per environment, with much more to learn and operate in four days.
- **Other free tiers (Render, Fly.io, Railway, Azure for Students).** Too little memory, sleeping services, or accounts the team could not open. None offers two always-on VMs with several GB of memory.
- **OCI Resource Manager instead of Actions.** Keeps state in OCI, but plans are run and reviewed in the OCI console, away from the PRs where the team works.
- **Push-based deploy over SSH from Actions.** It was the first version, but it needs an SSH private key in GitHub.
- **Building images on the VM.** Compiling Rust there takes long and competes with the running app; GHCR and native ARM runners are free for a public repository.

## Consequences

- Deploying is a push to `dev` or a merge to `main`; the VM is updated within about 2 minutes. Changing the infrastructure is a PR plus a manual run of the Infrastructure workflow.
- The images in GHCR must be public, because the VMs pull them without credentials. The code is already public, and no secret is baked into an image.
- Changing a secret is done in the OCI console; the VMs pick it up on their next check.
- 1 GB per VM is tight: each service has a memory limit, and swap absorbs peaks. If the load grows, A1 (more memory, also free) is the way up once it has capacity again.
- The reserved IPs keep the database team's allowlist and the DuckDNS names valid when a VM is recreated. A VM boots without internet for a minute or two, until Terraform attaches its reserved IP; cloud-init waits for it.
- NATS JetStream runs but nothing uses it yet: moving the event bus to it replaces ADR 0005 in its own ADR and issue. The same applies to storing documents in the buckets with presigned URLs; until then they stay in a Docker volume on the VM.
- Data that only lives on the VM (documents volume, NATS streams) has no backup yet.
