# One VM per environment in var.vm_environments: dev always, prod when it is
# added (#145). They share the network and the firewall rules.
locals {
  # Secrets each VM reads. setup.sh creates them and asks for the values in
  # Cloud Shell, so they never pass through Terraform or GitHub.
  secret_names = ["database-url", "jwt-secret", "duckdns-token", "simulator-token", "ftp-password", "mail-address", "mail-password", "cloudflare-token", "resend-api-key", "redsys-signing-key"]

  # One entry per (environment, secret), the shape for_each needs.
  vm_secrets = {
    for pair in setproduct(var.vm_environments, local.secret_names) :
    "${pair[0]}/${pair[1]}" => { environment = pair[0], name = pair[1] }
  }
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

# Documents' FTPS server (#548, #549): control port and the passive range of
# the "ftp" service in infra/deploy/docker-compose.prod.yml. Logins are forced
# onto explicit TLS.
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

# Own mail server (ADR 0011): SMTP in, submission with TLS, and IMAP over TLS.
# Outgoing port 25 is blocked by Google, so outgoing mail goes through Resend.
resource "google_compute_firewall" "mail" {
  name          = "amason-mail"
  network       = google_compute_network.main.name
  source_ranges = ["0.0.0.0/0"]
  target_tags   = ["amason-mail"]

  allow {
    protocol = "tcp"
    ports    = ["25", "465", "587", "993"]
  }
}

# The mail server's HTTPS API, only for the VMs of the project (ADR 0011): the
# API of the environment that does not host the server creates the employees'
# mailboxes there.
resource "google_compute_firewall" "mail_api" {
  name          = "amason-mail-api"
  network       = google_compute_network.main.name
  source_ranges = [google_compute_subnetwork.main.ip_cidr_range]
  target_tags   = ["amason-mail"]

  allow {
    protocol = "tcp"
    ports    = ["8443"]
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
resource "google_compute_address" "vm" {
  for_each = toset(var.vm_environments)

  name = "amason-${each.key}"
}

# The VM's own identity: it can only read its secrets, nothing else.
resource "google_service_account" "vm" {
  for_each = toset(var.vm_environments)

  account_id   = "amason-${each.key}-vm"
  display_name = "amasOn ${each.key} VM"
}

# The secrets themselves are created by setup.sh, so their values can be
# added before the first apply. Terraform only lets each VM read the ones of
# its own environment: prod cannot read dev's and the other way round.
resource "google_secret_manager_secret_iam_member" "vm" {
  for_each = local.vm_secrets

  secret_id = "amason-${each.value.environment}-${each.value.name}"
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.vm[each.value.environment].email}"
}

# tags: only the environment that runs the mail server opens the mail ports.
resource "google_compute_instance" "vm" {
  for_each = toset(var.vm_environments)

  name         = "amason-${each.key}"
  machine_type = var.machine_type
  tags         = concat(["amason-web"], each.key == var.mail_server_env ? ["amason-mail"] : [])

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
      nat_ip = google_compute_address.vm[each.key].address
      # Reverse DNS of the mail server, when its domain is verified.
      public_ptr_domain_name = var.mail_reverse_dns && each.key == var.mail_server_env ? "${var.mail_hostname}." : null
    }
  }

  service_account {
    email  = google_service_account.vm[each.key].email
    scopes = ["cloud-platform"] # Access is limited by IAM, not by scopes.
  }

  shielded_instance_config {
    enable_secure_boot = true
  }

  metadata = {
    block-project-ssh-keys = "true"
    # SSH through IAP with OS Login: access comes from IAM roles, not from
    # keys written into the instance.
    enable-oslogin = "TRUE"
    # Read by update-gcp.sh on every run, so changing them here reaches the
    # running VM without recreating it (cloud-init only runs on the first boot).
    amason-image-prefix      = var.image_prefix
    amason-duckdns-subdomain = lookup(var.duckdns_subdomains, each.key, "")
    amason-domain            = lookup(var.domains, each.key, "")
    amason-mail-domain       = lookup(var.mail_domains, each.key, "")
    amason-mail-server-env   = var.mail_server_env
    amason-auth-split        = lookup(var.auth_split, each.key, "off")
    # Every mail domain, for the VM that hosts the server: "dev=... prod=...".
    amason-mail-domains         = join(" ", [for env, domain in var.mail_domains : "${env}=${domain}" if domain != ""])
    amason-mail-hostname        = var.mail_hostname
    amason-mail-internal-domain = var.mail_internal_domain
    # Redsys test terminal: "<merchant code> <terminal>". Its key is a secret.
    amason-redsys-terminal = lookup(var.redsys_terminals, each.key, "")
    user-data = templatefile("${path.module}/cloud-init.yaml", {
      environment       = each.key
      image_prefix      = var.image_prefix
      duckdns_subdomain = lookup(var.duckdns_subdomains, each.key, "")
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
    replace_triggered_by = [terraform_data.bootstrap[each.key]]
  }
}

# The updater, its timer and the update script come from the "deploy" image
# and refresh themselves (update-gcp.sh), so they never need this. Only what
# cloud-init does once on the first boot does (installing Docker or gcloud,
# /etc/amason.env): raise the number in the same PR that changes that, and the
# next apply recreates the VMs, which boot with the new cloud-init. The
# static IP, the secrets and the DuckDNS name are kept; the
# Docker volumes (Caddy's certificate, local documents) are rebuilt.
# 1: the updater runs update-gcp.sh from the deploy image (FTP server, #143).
resource "terraform_data" "bootstrap" {
  for_each = toset(var.vm_environments)

  input = 1
}

# The dev VM was the only one before #145: keep it, its IP and its identity
# instead of recreating them under the new addresses.
moved {
  from = google_compute_address.dev
  to   = google_compute_address.vm["dev"]
}

moved {
  from = google_service_account.vm
  to   = google_service_account.vm["dev"]
}

moved {
  from = google_compute_instance.dev
  to   = google_compute_instance.vm["dev"]
}

moved {
  from = terraform_data.bootstrap
  to   = terraform_data.bootstrap["dev"]
}

moved {
  from = google_secret_manager_secret_iam_member.vm["database-url"]
  to   = google_secret_manager_secret_iam_member.vm["dev/database-url"]
}

moved {
  from = google_secret_manager_secret_iam_member.vm["jwt-secret"]
  to   = google_secret_manager_secret_iam_member.vm["dev/jwt-secret"]
}

moved {
  from = google_secret_manager_secret_iam_member.vm["duckdns-token"]
  to   = google_secret_manager_secret_iam_member.vm["dev/duckdns-token"]
}

moved {
  from = google_secret_manager_secret_iam_member.vm["simulator-token"]
  to   = google_secret_manager_secret_iam_member.vm["dev/simulator-token"]
}

moved {
  from = google_secret_manager_secret_iam_member.vm["ftp-password"]
  to   = google_secret_manager_secret_iam_member.vm["dev/ftp-password"]
}

# Daily backup of each VM's disk, which holds the documents volume, kept for 30
# days. The database is on the shared server and is not part of it.
resource "google_compute_resource_policy" "daily_backup" {
  name   = "amason-daily-backup"
  region = var.region

  snapshot_schedule_policy {
    schedule {
      daily_schedule {
        days_in_cycle = 1
        start_time    = "02:00" # UTC
      }
    }

    retention_policy {
      max_retention_days = 30
      # A recreated VM starts with an empty disk: the old snapshots must stay.
      on_source_disk_delete = "KEEP_AUTO_SNAPSHOTS"
    }
  }
}

resource "google_compute_disk_resource_policy_attachment" "daily_backup" {
  for_each = toset(var.vm_environments)

  name = google_compute_resource_policy.daily_backup.name
  disk = google_compute_instance.vm[each.key].name # The boot disk takes the VM's name.
  zone = var.zone

  # A recreated VM has a new disk, which needs the schedule again.
  lifecycle {
    replace_triggered_by = [google_compute_instance.vm[each.key].id]
  }
}
