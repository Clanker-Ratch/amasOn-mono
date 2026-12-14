output "public_ips" {
  description = "Send them to the database team so they allow the connections."
  value       = { for env, vm in oci_core_instance.app : env => vm.public_ip }
}

output "hostnames" {
  description = "HTTPS hostnames without a paid domain (sslip.io resolves them to the IP)."
  value       = { for env, vm in oci_core_instance.app : env => "${replace(vm.public_ip, ".", "-")}.sslip.io" }
}

output "buckets" {
  value = { for env, bucket in oci_objectstorage_bucket.documents : env => bucket.name }
}

output "vault" {
  description = "Where the app secrets are created by hand (see infra/README.md)."
  value       = { vault = oci_kms_vault.main.display_name, key = oci_kms_key.secrets.display_name }
}
