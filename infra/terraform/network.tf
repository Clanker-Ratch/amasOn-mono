# One VCN and one public subnet shared by both VMs (Always Free allows 2 VCNs).
resource "oci_core_vcn" "main" {
  compartment_id = var.compartment_ocid
  display_name   = "amason"
  cidr_blocks    = ["10.0.0.0/16"]
  dns_label      = "amason"
}

resource "oci_core_internet_gateway" "main" {
  compartment_id = var.compartment_ocid
  vcn_id         = oci_core_vcn.main.id
  display_name   = "amason"
}

resource "oci_core_route_table" "public" {
  compartment_id = var.compartment_ocid
  vcn_id         = oci_core_vcn.main.id
  display_name   = "amason-public"

  route_rules {
    destination       = "0.0.0.0/0"
    network_entity_id = oci_core_internet_gateway.main.id
  }
}

resource "oci_core_security_list" "public" {
  compartment_id = var.compartment_ocid
  vcn_id         = oci_core_vcn.main.id
  display_name   = "amason-public"

  egress_security_rules {
    destination = "0.0.0.0/0"
    protocol    = "all"
  }

  dynamic "ingress_security_rules" {
    for_each = toset([80, 443])
    content {
      source   = "0.0.0.0/0"
      protocol = "6" # TCP
      tcp_options {
        min = ingress_security_rules.value
        max = ingress_security_rules.value
      }
    }
  }

  # SSH is closed: nothing deploys over it. To log in, add your own IP to
  # admin_ssh_cidrs for a while (key authentication only, see cloud-init.yaml).
  dynamic "ingress_security_rules" {
    for_each = toset(var.admin_ssh_cidrs)
    content {
      source   = ingress_security_rules.value
      protocol = "6" # TCP
      tcp_options {
        min = 22
        max = 22
      }
    }
  }

  # Documents' FTPS server (#548, #549): control port and the passive range of
  # the "ftp" service in infra/deploy/docker-compose.prod.yml. Logins are
  # forced onto explicit TLS.
  dynamic "ingress_security_rules" {
    for_each = { control = [21, 21], passive = [30000, 30009] }
    content {
      source   = "0.0.0.0/0"
      protocol = "6" # TCP
      tcp_options {
        min = ingress_security_rules.value[0]
        max = ingress_security_rules.value[1]
      }
    }
  }

  # HTTP/3 (QUIC), served by Caddy.
  ingress_security_rules {
    source   = "0.0.0.0/0"
    protocol = "17" # UDP
    udp_options {
      min = 443
      max = 443
    }
  }
}

resource "oci_core_subnet" "public" {
  compartment_id    = var.compartment_ocid
  vcn_id            = oci_core_vcn.main.id
  display_name      = "amason-public"
  cidr_block        = "10.0.1.0/24"
  dns_label         = "public"
  route_table_id    = oci_core_route_table.public.id
  security_list_ids = [oci_core_security_list.public.id]
}
