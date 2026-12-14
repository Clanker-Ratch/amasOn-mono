terraform {
  required_version = ">= 1.12"

  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 8.12"
    }
  }

  # State lives in the private bucket "<project>-tfstate", created by hand
  # once (see infra/gcp/README.md). The bucket name is passed with
  # -backend-config so that the project id is not committed.
  backend "gcs" {
    prefix = "amason"
  }
}

provider "google" {
  project = var.project_id
  region  = var.region
  zone    = var.zone
}
