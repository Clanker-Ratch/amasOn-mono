output "public_ip" {
  description = "Send it to the database team so they allow the connections."
  value       = google_compute_address.dev.address
}

output "hostname" {
  value = (
    var.duckdns_subdomain != ""
    ? "${var.duckdns_subdomain}.duckdns.org"
    : "${replace(google_compute_address.dev.address, ".", "-")}.sslip.io"
  )
}

output "secrets" {
  description = "Add a value to each one in Cloud Shell (see infra/gcp/README.md)."
  value       = [for s in google_secret_manager_secret.app : s.secret_id]
}
