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
  description = "Home region of the tenancy: Always Free A1 capacity only exists there."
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

variable "vm_environments" {
  description = "Environments that get a VM. Only dev for now: eu-madrid-1 has had little A1 capacity, and one VM is easier to place. Add prod when there is capacity."
  type        = list(string)
  default     = ["dev"]

  validation {
    condition     = length(var.vm_environments) == length(distinct(var.vm_environments))
    error_message = "List each environment once."
  }
}

variable "availability_domain_index" {
  description = "Change it if the first availability domain has no A1 capacity."
  type        = number
  default     = 0
}

variable "environments" {
  description = "One VM and one bucket per environment."
  type = map(object({
    ocpus          = number
    memory_in_gbs  = number
    boot_volume_gb = number
  }))
  default = {
    # Together they use the whole Always Free A1 allowance (2 OCPU / 12 GB).
    # The whole stack uses well under 1 GB of RAM per VM.
    dev  = { ocpus = 1, memory_in_gbs = 6, boot_volume_gb = 50 }
    prod = { ocpus = 1, memory_in_gbs = 6, boot_volume_gb = 50 }
  }

  # Always Free limits for the tenancy: 2 A1 OCPUs and 12 GB of memory
  # (halved by Oracle in 2026, it was 4 / 24) and 200 GB of block storage
  # (boot volumes included). Going over is billed on
  # a Pay As You Go account, so the plan must fail instead.
  validation {
    condition     = sum([for env in values(var.environments) : env.ocpus]) <= 2
    error_message = "The A1 OCPUs of all environments must add up to 2 or fewer (Always Free)."
  }
  validation {
    condition     = sum([for env in values(var.environments) : env.memory_in_gbs]) <= 12
    error_message = "The memory of all environments must add up to 12 GB or less (Always Free)."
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
