# Tag that tells each VM's environment apart. The dynamic groups amason-dev
# and amason-prod (created by hand, see docs/deployment.md) match on it, so a VM
# can only read the secrets of its own environment.
resource "oci_identity_tag_namespace" "amason" {
  compartment_id = var.compartment_ocid
  name           = "amason"
  description    = "amasOn deployment"
}

resource "oci_identity_tag" "environment" {
  tag_namespace_id = oci_identity_tag_namespace.amason.id
  name             = "environment"
  description      = "dev or prod"
}

# A DEFAULT (shared) vault with a software-protected key: both are Always
# Free. Virtual private vaults and HSM keys beyond 20 versions are not.
resource "oci_kms_vault" "main" {
  compartment_id = var.compartment_ocid
  display_name   = "amason"
  vault_type     = "DEFAULT"
}

resource "oci_kms_key" "secrets" {
  compartment_id      = var.compartment_ocid
  display_name        = "amason-secrets"
  management_endpoint = oci_kms_vault.main.management_endpoint
  protection_mode     = "SOFTWARE"

  key_shape {
    algorithm = "AES"
    length    = 32
  }
}

# The secret values are typed in the OCI console, not here, so they never
# go through GitHub or the Terraform state.
resource "oci_identity_policy" "vm_secrets" {
  compartment_id = var.compartment_ocid
  name           = "amason-vm-secrets"
  description    = "Each VM reads only the secrets of its environment"
  statements = [
    for env in keys(var.environments) :
    "Allow dynamic-group amason-${env} to read secret-bundles in compartment id ${var.compartment_ocid} where target.secret.name = /amason-${env}-*/"
  ]
}
