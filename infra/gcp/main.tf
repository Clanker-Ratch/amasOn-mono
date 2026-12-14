# Only dev runs on GCP for now, while Oracle has no A1 capacity. prod stays
# on Oracle (infra/terraform).
locals {
  environment = "dev"
  name        = "amason-${local.environment}"
  # Secrets the VM reads. The values are added by hand in Cloud Shell, so they
  # never pass through Terraform or GitHub (see infra/gcp/README.md).
  secrets = ["database-url", "jwt-secret", "duckdns-token", "simulator-token"]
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

resource "google_secret_manager_secret" "app" {
  for_each = toset(local.secrets)

  secret_id = "${local.name}-${each.key}"

  replication {
    user_managed {
      replicas {
        location = var.region
      }
    }
  }
}

resource "google_secret_manager_secret_iam_member" "vm" {
  for_each = google_secret_manager_secret.app

  secret_id = each.value.id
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
      update_script     = file("${path.module}/update.sh")
    })
  }

  allow_stopping_for_update = true

  # A newer Ubuntu image or an edited cloud-init must not recreate a running
  # VM. The app itself is updated by the VM (see update.sh).
  lifecycle {
    ignore_changes = [boot_disk[0].initialize_params[0].image, metadata["user-data"]]
  }
}
