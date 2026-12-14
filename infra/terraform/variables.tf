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
    # The tenancy's A1 limit is 2 OCPU / 12 GB in total (Limits page), below
    # the Always Free 4 / 24. The whole stack uses well under 1 GB of RAM.
    dev  = { ocpus = 1, memory_in_gbs = 6, boot_volume_gb = 50 }
    prod = { ocpus = 1, memory_in_gbs = 6, boot_volume_gb = 50 }
  }

  # Always Free limits for the tenancy: 4 A1 OCPUs, 24 GB of memory and
  # 200 GB of block storage (boot volumes included). Going over is billed on
  # a Pay As You Go account, so the plan must fail instead.
  validation {
    condition     = sum([for env in values(var.environments) : env.ocpus]) <= 4
    error_message = "The A1 OCPUs of all environments must add up to 4 or fewer (Always Free)."
  }
  validation {
    condition     = sum([for env in values(var.environments) : env.memory_in_gbs]) <= 24
    error_message = "The memory of all environments must add up to 24 GB or less (Always Free)."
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
