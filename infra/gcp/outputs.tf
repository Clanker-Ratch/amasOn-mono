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
