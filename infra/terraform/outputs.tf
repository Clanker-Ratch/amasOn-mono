output "public_ips" {
  description = "Send them to the database team so they allow the connections."
  value       = { for env, ip in oci_core_public_ip.app : env => ip.ip_address }
}

output "hostnames" {
  description = "HTTPS hostname of each environment: its DuckDNS name, or <ip>.sslip.io without one."
  value = {
    for env, ip in oci_core_public_ip.app : env => (
      lookup(var.duckdns_subdomains, env, "") != ""
      ? "${var.duckdns_subdomains[env]}.duckdns.org"
      : "${replace(ip.ip_address, ".", "-")}.sslip.io"
    )
  }
}

output "buckets" {
  value = { for env, bucket in oci_objectstorage_bucket.documents : env => bucket.name }
}

output "vault" {
  description = "Where the app secrets are created by hand (see docs/deployment.md)."
  value       = { vault = oci_kms_vault.main.display_name, key = oci_kms_key.secrets.display_name }
}
