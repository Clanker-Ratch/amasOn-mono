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

variable "duckdns_subdomain" {
  type        = string
  description = "DuckDNS name of dev, without .duckdns.org. Empty uses <ip>.sslip.io."
  default     = "amason-dev"
}

variable "machine_type" {
  type    = string
  default = "e2-medium" # 2 vCPU, 4 GB: paid by the trial credit.

  # Keeps a typo from creating a large machine that burns the credit.
  validation {
    condition     = contains(["e2-micro", "e2-small", "e2-medium"], var.machine_type)
    error_message = "Only e2-micro, e2-small or e2-medium: the trial credit must last."
  }
}
