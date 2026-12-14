variable "tenancy_ocid" {
  type = string
}

variable "user_ocid" {
  type = string
}

variable "fingerprint" {
  type = string
}

variable "private_key_path" {
  type = string
}

variable "region" {
  description = "Home region of the tenancy: Always Free compute only exists there."
  type        = string
}

variable "compartment_ocid" {
  type = string
}

variable "ssh_public_key" {
  description = "Public key for logging in to the VMs by hand. Its private half never goes to GitHub."
  type        = string
}

variable "image_prefix" {
  description = "GHCR path of the images. They must be public: the VMs pull them without credentials."
  type        = string
  default     = "ghcr.io/clanker-ratch/amason-mono"
}

variable "duckdns_subdomains" {
  description = "DuckDNS subdomain of each environment (without .duckdns.org). Without one, the VM uses <ip>.sslip.io."
  type        = map(string)
  default = {
    dev  = "amason-dev"
    prod = "amason-prod"
  }
}

variable "admin_ssh_cidrs" {
  description = "CIDRs allowed to reach SSH, e.g. [\"203.0.113.10/32\"]. Empty keeps port 22 closed."
  type        = list(string)
  default     = []
}

variable "availability_domain_index" {
  description = "Change it if the first availability domain has no capacity."
  type        = number
  default     = 0
}

variable "environments" {
  description = "One VM and one bucket per environment."
  type = map(object({
    boot_volume_gb = number
  }))
  default = {
    dev  = { boot_volume_gb = 50 }
    prod = { boot_volume_gb = 50 }
  }

  # Always Free limits for the tenancy: 2 VM.Standard.E2.1.Micro instances
  # and 200 GB of block storage (boot volumes included). Going over is billed
  # on a Pay As You Go account, so the plan must fail instead.
  validation {
    condition     = length(var.environments) <= 2
    error_message = "Always Free includes 2 VM.Standard.E2.1.Micro instances: at most 2 environments."
  }
  validation {
    condition     = sum([for env in values(var.environments) : env.boot_volume_gb]) <= 200
    error_message = "The boot volumes must add up to 200 GB or less (Always Free)."
  }
  validation {
    # 47 GB is the smallest boot volume OCI accepts.
    condition     = alltrue([for env in values(var.environments) : env.boot_volume_gb >= 47])
    error_message = "Each boot volume needs at least 47 GB."
  }
}
