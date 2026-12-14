# dev on Google Cloud

While Oracle has no A1 capacity in Madrid, dev runs on one GCP VM
(`e2-medium`, `europe-southwest1`) paid by the free trial credit. prod stays
on Oracle (`infra/terraform`). The VM works like the Oracle ones: every
2 minutes it pulls `deploy:dev` from GHCR, reads its secrets and runs Compose.
Only the secrets source (Secret Manager) and the updater (`update.sh`) change.

| What | Name |
|------|------|
| VM | `amason-dev`, Ubuntu 24.04, 30 GB disk |
| Static IP | `amason-dev` |
| Firewall | 80/443 TCP and 443 UDP open; 22 only through IAP |
| Secrets | `amason-dev-database-url`, `-jwt-secret`, `-duckdns-token`, `-simulator-token` |
| Terraform state | bucket `<project>-tfstate` |

## One-time setup (Cloud Shell)

GitHub Actions signs in with Workload Identity Federation: no key is created.
The provider only accepts tokens from this repository (by its id, so a rename
does not break it).

```sh
bash <(curl -fsSL https://raw.githubusercontent.com/Clanker-Ratch/amasOn-mono/dev/infra/gcp/setup.sh) <project-id>
```

[`setup.sh`](setup.sh) enables the APIs, creates the state bucket, the
`amason-terraform` account and the trust. It is safe to run again. At the end
it prints `GCP_PROJECT_ID` and `GCP_PROJECT_NUMBER`.

Then add both values as repository variables in GitHub (*Settings > Secrets
and variables > Actions > Variables*). They are not secret.

## Create or update

*Actions > Infrastructure > Run workflow*, with `cloud: gcp`, then `plan` or
`apply`. The run summary shows the IP and the hostname.

## Secrets

After the first apply, add each value in Cloud Shell. `read -s` keeps it out
of the screen and the shell history; it never goes through GitHub.

```sh
for s in database-url jwt-secret duckdns-token; do
  read -rsp "amason-dev-$s: " v; echo
  printf '%s' "$v" | gcloud secrets versions add "amason-dev-$s" --data-file=-
done
```

`simulator-token` is optional: the simulator only runs when it has a value.
To change a secret, add a new version; the VM picks it up within 2 minutes.

## Look inside the VM

```sh
gcloud compute ssh amason-dev --zone europe-southwest1-a --tunnel-through-iap
journalctl -u amason-update -n 50
```
