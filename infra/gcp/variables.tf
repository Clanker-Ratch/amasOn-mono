variable "project_id" {
  type        = string
  description = "GCP project that holds everything (free trial)."
}

variable "region" {
  type    = string
  default = "europe-southwest1" # Madrid
}

variable "zone" {
  type    = string
  default = "europe-southwest1-a"
}

variable "image_prefix" {
  type        = string
  description = "Registry path of the images built by the Deploy workflow."
  default     = "ghcr.io/clanker-ratch/amason-mono"
}

variable "duckdns_subdomains" {
  type        = map(string)
  description = "DuckDNS name of each environment, without .duckdns.org. A missing or empty one uses <ip>.sslip.io."
  default = {
    dev  = "amason-dev"
    prod = "amas0n"
  }
}

variable "domains" {
  type        = map(string)
  description = "Own domain name of each environment (for example amas0n.me). It is served once its DNS records point at the VM; the DuckDNS and sslip.io names keep working. A missing or empty one serves only those."
  default = {
    dev  = "dev.amas0n.me"
    prod = "amas0n.me"
  }
}

variable "mail_domains" {
  type        = map(string)
  description = "Domain of the own mail server of each environment (ADR 0011). Only prod by default: Resend's free plan verifies one domain. A missing or empty one means no mail server there and Gmail as before."
  default = {
    prod = "amas0n.me"
  }
}

variable "vm_environments" {
  type        = list(string)
  description = "Environments that get a VM. prod costs a second e2-medium of the trial credit: see docs/deployment.md."
  default     = ["dev", "prod"]

  validation {
    condition     = alltrue([for e in var.vm_environments : contains(["dev", "prod"], e)])
    error_message = "Only dev and prod exist (the Deploy workflow moves those two tags)."
  }
}

variable "machine_type" {
  type    = string
  default = "e2-medium" # 2 vCPU, 4 GB, for each VM: paid by the trial credit.

  # Keeps a typo from creating a large machine that burns the credit.
  validation {
    condition     = contains(["e2-micro", "e2-small", "e2-medium"], var.machine_type)
    error_message = "Only e2-micro, e2-small or e2-medium: the trial credit must last."
  }
}

variable "auth_split" {
  type        = map(string)
  default     = { dev = "warmup" }
  description = "Auth cutover per environment. warmup runs the service with legacy routing, on changes Caddy, off is the monolith."

  validation {
    condition     = alltrue([for mode in values(var.auth_split) : contains(["off", "warmup", "on"], mode)])
    error_message = "Auth cutover mode must be off, warmup or on."
  }
}
