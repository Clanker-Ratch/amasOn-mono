locals {
  # The only Always Free shape with several GB of memory per VM. Fixed here on
  # purpose: it must not become a variable that someone changes to a paid one.
  shape = "VM.Standard.A1.Flex"

  # Environments that get a VM now. The others keep their bucket and vault
  # policy, so adding a VM later changes nothing else.
  vm_environments = { for env, cfg in var.environments : env => cfg if contains(var.vm_environments, env) }
}

data "oci_identity_availability_domains" "all" {
  compartment_id = var.tenancy_ocid
}

# Latest Ubuntu 24.04 image built for ARM (A1).
data "oci_core_images" "ubuntu_arm" {
  compartment_id           = var.compartment_ocid
  operating_system         = "Canonical Ubuntu"
  operating_system_version = "24.04"
  shape                    = local.shape
  sort_by                  = "TIMECREATED"
  sort_order               = "DESC"
}

resource "oci_core_instance" "app" {
  for_each = local.vm_environments

  compartment_id      = var.compartment_ocid
  availability_domain = data.oci_identity_availability_domains.all.availability_domains[var.availability_domain_index].name
  display_name        = "amason-${each.key}"
  shape               = local.shape

  shape_config {
    ocpus         = each.value.ocpus
    memory_in_gbs = each.value.memory_in_gbs
  }

  source_details {
    source_type             = "image"
    source_id               = data.oci_core_images.ubuntu_arm.images[0].id
    boot_volume_size_in_gbs = each.value.boot_volume_gb
  }

  create_vnic_details {
    subnet_id = oci_core_subnet.public.id
    # The public IP is the reserved one below, which survives recreating the VM.
    assign_public_ip = false
    hostname_label   = "amason-${each.key}"
  }

  defined_tags = {
    "${oci_identity_tag_namespace.amason.name}.${oci_identity_tag.environment.name}" = each.key
  }

  metadata = {
    ssh_authorized_keys = var.ssh_public_key
    user_data = base64encode(templatefile("${path.module}/cloud-init.yaml", {
      environment       = each.key
      vault_ocid        = oci_kms_vault.main.id
      image_prefix      = var.image_prefix
      duckdns_subdomain = lookup(var.duckdns_subdomains, each.key, "")
    }))
  }

  # A newer Ubuntu image or an edited cloud-init must not destroy a running
  # VM: its ephemeral public IP would change. Recreate it on purpose instead.
  # The app itself is updated by the VM (see infra/deploy/update.sh).
  lifecycle {
    ignore_changes = [source_details[0].source_id, metadata]
  }
}

# Reserved public IPs keep the same address when a VM is recreated, so the
# DuckDNS names and the database team's allowlist stay valid. Free Tier
# accounts have a limit on them; below 2, apply stops with LimitExceeded.
data "oci_core_vnic_attachments" "app" {
  for_each = local.vm_environments

  compartment_id = var.compartment_ocid
  instance_id    = oci_core_instance.app[each.key].id
}

data "oci_core_private_ips" "app" {
  for_each = local.vm_environments

  vnic_id = data.oci_core_vnic_attachments.app[each.key].vnic_attachments[0].vnic_id
}

resource "oci_core_public_ip" "app" {
  for_each = local.vm_environments

  compartment_id = var.compartment_ocid
  display_name   = "amason-${each.key}"
  lifetime       = "RESERVED"
  private_ip_id  = data.oci_core_private_ips.app[each.key].private_ips[0].id
}
