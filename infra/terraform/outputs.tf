output "public_ips" {
  description = "Value for the DEPLOY_HOST variable of each GitHub environment."
  value       = { for env, vm in oci_core_instance.app : env => vm.public_ip }
}

output "hostnames" {
  description = "HTTPS hostnames without a paid domain (sslip.io resolves them to the IP)."
  value       = { for env, vm in oci_core_instance.app : env => "${replace(vm.public_ip, ".", "-")}.sslip.io" }
}

output "buckets" {
  value = { for env, bucket in oci_objectstorage_bucket.documents : env => bucket.name }
}
