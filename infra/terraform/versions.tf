terraform {
  # 1.12 is the first release with the native "oci" backend.
  required_version = ">= 1.12"

  required_providers {
    oci = {
      source  = "oracle/oci"
      version = "~> 9.16"
    }
  }

  # State lives in the private bucket "amason-tfstate", created by hand once.
  # namespace and the credentials are passed with -backend-config so that no
  # tenancy data is committed (see docs/deployment.md).
  backend "oci" {
    bucket = "amason-tfstate"
    key    = "amason/terraform.tfstate"
  }
}

provider "oci" {
  tenancy_ocid     = var.tenancy_ocid
  user_ocid        = var.user_ocid
  fingerprint      = var.fingerprint
  private_key_path = var.private_key_path
  region           = var.region
}
