# Only dev runs on GCP for now, while Oracle has no A1 capacity. prod stays
# on Oracle (infra/terraform).
locals {
  environment = "dev"
  name        = "amason-${local.environment}"
  # Secrets the VM reads. setup.sh creates them and asks for the values in
  # Cloud Shell, so they never pass through Terraform or GitHub.
  secrets = ["database-url", "jwt-secret", "duckdns-token", "simulator-token", "ftp-password"]
}

resource "google_compute_network" "main" {
  name                    = "amason"
  auto_create_subnetworks = false
}

resource "google_compute_subnetwork" "main" {
  name          = "amason"
  network       = google_compute_network.main.id
  ip_cidr_range = "10.10.0.0/24"
}

resource "google_compute_firewall" "web" {
  name          = "amason-web"
  network       = google_compute_network.main.name
  source_ranges = ["0.0.0.0/0"]
  target_tags   = ["amason-web"]

  allow {
    protocol = "tcp"
    ports    = ["80", "443"]
  }

  # HTTP/3 (QUIC), which Caddy serves.
  allow {
    protocol = "udp"
    ports    = ["443"]
  }
}

# Document FTP server (#143, #144): control port and the passive range of
# infra/deploy/ftp/vsftpd.conf. Logins are forced onto explicit TLS.
resource "google_compute_firewall" "ftp" {
  name          = "amason-ftp"
  network       = google_compute_network.main.name
  source_ranges = ["0.0.0.0/0"]
  target_tags   = ["amason-web"]

  allow {
    protocol = "tcp"
    ports    = ["21", "30000-30009"]
  }
}

# SSH only through Identity-Aware Proxy ("gcloud compute ssh --tunnel-through-iap"
# from Cloud Shell): port 22 is closed to the internet.
resource "google_compute_firewall" "iap_ssh" {
  name          = "amason-iap-ssh"
  network       = google_compute_network.main.name
  source_ranges = ["35.235.240.0/20"]
  target_tags   = ["amason-web"]

  allow {
    protocol = "tcp"
    ports    = ["22"]
  }
}

# Static, so the DuckDNS name and the database team's allowlist survive a
# recreated VM.
resource "google_compute_address" "dev" {
  name = local.name
}

# The VM's own identity: it can only read its secrets, nothing else.
resource "google_service_account" "vm" {
  account_id   = "${local.name}-vm"
  display_name = "amasOn ${local.environment} VM"
}

# The secrets themselves are created by setup.sh, so their values can be
# added before the first apply. Terraform only lets the VM read them.
resource "google_secret_manager_secret_iam_member" "vm" {
  for_each = toset(local.secrets)

  secret_id = "${local.name}-${each.key}"
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.vm.email}"
}

resource "google_compute_instance" "dev" {
  name         = local.name
  machine_type = var.machine_type
  tags         = ["amason-web"]

  boot_disk {
    initialize_params {
      image = "ubuntu-os-cloud/ubuntu-2404-lts-amd64"
      size  = 30
      type  = "pd-balanced"
    }
  }

  network_interface {
    subnetwork = google_compute_subnetwork.main.id
    access_config {
      nat_ip = google_compute_address.dev.address
    }
  }

  service_account {
    email  = google_service_account.vm.email
    scopes = ["cloud-platform"] # Access is limited by IAM, not by scopes.
  }

  shielded_instance_config {
    enable_secure_boot = true
  }

  metadata = {
    block-project-ssh-keys = "true"
    user-data = templatefile("${path.module}/cloud-init.yaml", {
      environment       = local.environment
      image_prefix      = var.image_prefix
      duckdns_subdomain = var.duckdns_subdomain
      updater           = file("${path.module}/../deploy/gcp-vm/amason-update")
      updater_service   = file("${path.module}/../deploy/gcp-vm/amason-update.service")
      updater_timer     = file("${path.module}/../deploy/gcp-vm/amason-update.timer")
    })
  }

  allow_stopping_for_update = true

  # A newer Ubuntu image or an edited cloud-init must not recreate a running
  # VM. The app itself is updated by the VM (see infra/deploy/update-gcp.sh).
  # What cloud-init does on the first boot is the one thing the VM cannot
  # update by itself: see terraform_data.bootstrap below.
  lifecycle {
    ignore_changes       = [boot_disk[0].initialize_params[0].image, metadata["user-data"]]
    replace_triggered_by = [terraform_data.bootstrap]
  }
}

# The updater, its timer and the update script come from the "deploy" image
# and refresh themselves (update-gcp.sh), so they never need this. Only what
# cloud-init does once on the first boot does (installing Docker or gcloud,
# /etc/amason.env): raise the number in the same PR that changes that, and the
# next apply recreates the VM, which boots with the new cloud-init. The
# static IP, the secrets and the DuckDNS name are kept; the
# Docker volumes (Caddy's certificate, local documents) are rebuilt.
# 1: the updater runs update-gcp.sh from the deploy image (FTP server, #143).
resource "terraform_data" "bootstrap" {
  input = 1
}
