output "public_ips" {
  description = "Send each IP to the database team so they allow the connections."
  value       = { for env, address in google_compute_address.vm : env => address.address }
}

output "hostnames" {
  value = {
    for env, address in google_compute_address.vm : env => (
      lookup(var.duckdns_subdomains, env, "") != ""
      ? "${var.duckdns_subdomains[env]}.duckdns.org"
      : "${replace(address.address, ".", "-")}.sslip.io"
    )
  }
}

output "dns_records" {
  description = "A records to create for each environment's own domain (see docs/deployment.md)."
  value = {
    for env, address in google_compute_address.vm : env => lookup(var.domains, env, "") == "" ? [] : [
      "${var.domains[env]} -> ${address.address}",
      "*.${var.domains[env]} -> ${address.address}",
    ]
  }
}
