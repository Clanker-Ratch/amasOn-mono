locals {
  # The only Always Free shape with several GB of memory per VM. Fixed here on
  # purpose: it must not become a variable that someone changes to a paid one.
  shape = "VM.Standard.A1.Flex"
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
  for_each = var.environments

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
    subnet_id        = oci_core_subnet.public.id
    assign_public_ip = true
    hostname_label   = "amason-${each.key}"
  }

  defined_tags = {
    "${oci_identity_tag_namespace.amason.name}.${oci_identity_tag.environment.name}" = each.key
  }

  metadata = {
    ssh_authorized_keys = var.ssh_public_key
    user_data = base64encode(templatefile("${path.module}/cloud-init.yaml", {
      environment  = each.key
      vault_ocid   = oci_kms_vault.main.id
      image_prefix = var.image_prefix
    }))
  }

  # A newer Ubuntu image or an edited cloud-init must not destroy a running
  # VM: its ephemeral public IP would change. Recreate it on purpose instead.
  # The app itself is updated by the VM (see infra/deploy/update.sh).
  lifecycle {
    ignore_changes = [source_details[0].source_id, metadata]
  }
}
