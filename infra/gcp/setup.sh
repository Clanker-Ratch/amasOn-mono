#!/usr/bin/env bash
# One-time setup of the GCP project, run in Cloud Shell by a project owner.
# Creates the Terraform state bucket, the account Terraform uses and the
# Workload Identity Federation trust with this repository. Safe to run again.
set -euo pipefail

PROJECT_ID=${1:?usage: setup.sh <project-id> [environment...]}
shift
# The environments whose secrets are asked for: dev and prod by default.
ENVIRONMENTS=${*:-dev prod}
REGION=europe-southwest1
# Clanker-Ratch/amasOn-mono. The id, unlike the name, survives a rename.
REPO_ID=1490975970

gcloud config set project "$PROJECT_ID" --quiet
PROJECT_NUMBER=$(gcloud projects describe "$PROJECT_ID" --format='value(projectNumber)')
SA="amason-terraform@$PROJECT_ID.iam.gserviceaccount.com"
BUCKET="gs://$PROJECT_ID-tfstate"

gcloud services enable compute.googleapis.com secretmanager.googleapis.com \
	iam.googleapis.com iamcredentials.googleapis.com sts.googleapis.com

if ! gcloud storage buckets describe "$BUCKET" > /dev/null 2>&1; then
	gcloud storage buckets create "$BUCKET" --location="$REGION" \
		--uniform-bucket-level-access --public-access-prevention
fi
gcloud storage buckets update "$BUCKET" --versioning

if ! gcloud iam service-accounts describe "$SA" > /dev/null 2>&1; then
	gcloud iam service-accounts create amason-terraform --display-name="Terraform from GitHub Actions"
fi
for role in roles/compute.admin roles/iam.serviceAccountAdmin \
	roles/iam.serviceAccountUser roles/secretmanager.admin; do
	gcloud projects add-iam-policy-binding "$PROJECT_ID" --member="serviceAccount:$SA" \
		--role="$role" --condition=None --quiet > /dev/null
done
gcloud storage buckets add-iam-policy-binding "$BUCKET" \
	--member="serviceAccount:$SA" --role=roles/storage.objectAdmin > /dev/null

if ! gcloud iam workload-identity-pools describe github --location=global > /dev/null 2>&1; then
	gcloud iam workload-identity-pools create github --location=global --display-name="GitHub Actions"
fi
if ! gcloud iam workload-identity-pools providers describe amason-mono --location=global \
	--workload-identity-pool=github > /dev/null 2>&1; then
	# Only tokens issued to this repository are accepted.
	gcloud iam workload-identity-pools providers create-oidc amason-mono --location=global \
		--workload-identity-pool=github --issuer-uri=https://token.actions.githubusercontent.com \
		--attribute-mapping="google.subject=assertion.sub,attribute.repository_id=assertion.repository_id" \
		--attribute-condition="assertion.repository_id=='$REPO_ID'"
fi
gcloud iam service-accounts add-iam-policy-binding "$SA" --role=roles/iam.workloadIdentityUser \
	--member="principalSet://iam.googleapis.com/projects/$PROJECT_NUMBER/locations/global/workloadIdentityPools/github/attribute.repository_id/$REPO_ID" > /dev/null

# The app secrets. The containers are created here, not by Terraform, so the
# values can be added before the first apply. Terraform only lets the VM
# read them.
for env in $ENVIRONMENTS; do
	# auth-database-url is optional: the database has a single account, which
	# database-url already holds.
	for name in database-url auth-database-url jwt-secret duckdns-token simulator-token ftp-password mail-address mail-password; do
		secret="amason-$env-$name"
		if ! gcloud secrets describe "$secret" > /dev/null 2>&1; then
			gcloud secrets create "$secret" --replication-policy=user-managed --locations="$REGION"
		fi
		# read -s: the value is neither shown nor kept in the shell history.
		read -rsp "Value for $secret (Enter keeps the current one): " value
		echo
		if [ -n "$value" ]; then
			printf '%s' "$value" | gcloud secrets versions add "$secret" --data-file=- > /dev/null
			echo "  saved"
		fi
	done
done

echo
echo "Done. Add these repository variables in GitHub (Settings > Secrets and variables > Actions > Variables):"
echo "  GCP_PROJECT_ID=$PROJECT_ID"
echo "  GCP_PROJECT_NUMBER=$PROJECT_NUMBER"
