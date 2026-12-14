#!/usr/bin/env bash
# GCP variant of infra/deploy/update.sh: same steps, but the secrets come from
# Secret Manager and the public IP from the metadata server. cloud-init installs
# it on the VM, which runs it every 2 minutes (amason-update.timer).
# pipefail: a failed gcloud call must not hide behind another command.
set -euo pipefail
# The google-cloud-cli snap lives in /snap/bin, which systemd leaves out.
PATH="$PATH:/snap/bin"
# shellcheck source=/dev/null # Written by cloud-init.
. /etc/amason.env
cd /opt/amason
umask 077

# One secret of this environment. The VM's service account can only read
# amason-<its environment>-* (see main.tf).
secret() {
	gcloud secrets versions access latest --secret "amason-$AMASON_ENV-$1" --quiet
}

required_secret() {
	if ! value=$(secret "$1") || [ -z "$value" ]; then
		echo "Could not read amason-$AMASON_ENV-$1: add a value in Secret Manager (infra/gcp/README.md)" >&2
		exit 1
	fi
	printf '%s' "$value"
}

# Compose expands "$" inside env files, so it is doubled to keep values intact.
esc() { printf '%s' "$1" | sed 's/\$/$$/g'; }

# Writes the file only when its content changes: Compose then restarts only
# the containers whose configuration really changed.
write_if_changed() {
	cat > "$1.new"
	if cmp -s "$1.new" "$1"; then rm "$1.new"; else mv "$1.new" "$1"; fi
}

database_url=$(required_secret database-url)
jwt_secret=$(required_secret jwt-secret)
# Optional: the simulator only runs when this secret exists.
simulator_token=$(secret simulator-token 2> /dev/null || true)

# The public IP is static, so it is asked once and kept.
[ -s public-ip ] || curl -fsS -H 'Metadata-Flavor: Google' \
	http://metadata.google.internal/computeMetadata/v1/instance/network-interfaces/0/access-configs/0/external-ip > public-ip
public_ip=$(cat public-ip)
duckdns_token=$(secret duckdns-token 2> /dev/null || true)

if [ -n "${DUCKDNS_SUBDOMAIN:-}" ] && [ -n "$duckdns_token" ]; then
	# Point the DuckDNS name at this VM, once per IP. The URL holding the token
	# goes through stdin (-K -), so it never shows up in the process list.
	if [ "$(cat duckdns-ip 2> /dev/null)" != "$public_ip" ]; then
		answer=$(printf 'url = "https://www.duckdns.org/update?domains=%s&token=%s&ip=%s"\n' \
			"$DUCKDNS_SUBDOMAIN" "$duckdns_token" "$public_ip" | curl -fsS -K -)
		if [ "$answer" != "OK" ]; then
			echo "DuckDNS did not accept the update: check the subdomain and amason-$AMASON_ENV-duckdns-token" >&2
			exit 1
		fi
		echo "$public_ip" > duckdns-ip
	fi
	site_address="$DUCKDNS_SUBDOMAIN.duckdns.org"
else
	# sslip.io resolves 1-2-3-4.sslip.io to 1.2.3.4: HTTPS without any domain.
	site_address="$(tr . - < public-ip).sslip.io"
fi

{
	echo "IMAGE_PREFIX=$IMAGE_PREFIX"
	echo "IMAGE_TAG=$AMASON_ENV"
	echo "SITE_ADDRESS=$site_address"
	if [ -n "$simulator_token" ]; then
		echo "COMPOSE_PROFILES=simulator"
		echo "SIMULATOR_TOKEN=$(esc "$simulator_token")"
	fi
} | write_if_changed .env

{
	echo "DATABASE_URL=$(esc "$database_url")"
	echo "JWT_SECRET=$(esc "$jwt_secret")"
} | write_if_changed api.env

docker compose -f docker-compose.prod.yml pull --quiet
docker compose -f docker-compose.prod.yml up -d --remove-orphans
docker image prune -f > /dev/null
