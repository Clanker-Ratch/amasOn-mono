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
