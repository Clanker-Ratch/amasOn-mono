data "oci_objectstorage_namespace" "this" {
  compartment_id = var.tenancy_ocid
}

# One private bucket per environment. The API will hand out presigned URLs
# after checking permissions in the database; nothing is public.
resource "oci_objectstorage_bucket" "documents" {
  for_each = var.environments

  compartment_id = var.compartment_ocid
  namespace      = data.oci_objectstorage_namespace.this.namespace
  name           = "amason-${each.key}-documents"
  access_type    = "NoPublicAccess"
  # Standard is the tier the Always Free 20 GB applies to.
  storage_tier = "Standard"
  versioning   = "Disabled"
}
