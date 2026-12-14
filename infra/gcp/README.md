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
PROJECT_ID=amason-juan-2026
REPO_ID=1490975970   # Clanker-Ratch/amasOn-mono
gcloud config set project "$PROJECT_ID"
PROJECT_NUMBER=$(gcloud projects describe "$PROJECT_ID" --format='value(projectNumber)')

gcloud services enable compute.googleapis.com secretmanager.googleapis.com \
  iam.googleapis.com iamcredentials.googleapis.com sts.googleapis.com

# Terraform state
gcloud storage buckets create "gs://$PROJECT_ID-tfstate" --location=europe-southwest1 \
  --uniform-bucket-level-access --public-access-prevention
gcloud storage buckets update "gs://$PROJECT_ID-tfstate" --versioning

# Account used by Terraform
gcloud iam service-accounts create amason-terraform --display-name="Terraform from GitHub Actions"
SA="amason-terraform@$PROJECT_ID.iam.gserviceaccount.com"
for role in roles/compute.admin roles/iam.serviceAccountAdmin \
  roles/iam.serviceAccountUser roles/secretmanager.admin; do
  gcloud projects add-iam-policy-binding "$PROJECT_ID" --member="serviceAccount:$SA" \
    --role="$role" --condition=None --quiet > /dev/null
done
gcloud storage buckets add-iam-policy-binding "gs://$PROJECT_ID-tfstate" \
  --member="serviceAccount:$SA" --role=roles/storage.objectAdmin

# GitHub -> GCP trust
gcloud iam workload-identity-pools create github --location=global --display-name="GitHub Actions"
gcloud iam workload-identity-pools providers create-oidc amason-mono --location=global \
  --workload-identity-pool=github --issuer-uri=https://token.actions.githubusercontent.com \
  --attribute-mapping="google.subject=assertion.sub,attribute.repository_id=assertion.repository_id" \
  --attribute-condition="assertion.repository_id=='$REPO_ID'"
gcloud iam service-accounts add-iam-policy-binding "$SA" --role=roles/iam.workloadIdentityUser \
  --member="principalSet://iam.googleapis.com/projects/$PROJECT_NUMBER/locations/global/workloadIdentityPools/github/attribute.repository_id/$REPO_ID"

echo "GCP_PROJECT_ID=$PROJECT_ID  GCP_PROJECT_NUMBER=$PROJECT_NUMBER"
```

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
