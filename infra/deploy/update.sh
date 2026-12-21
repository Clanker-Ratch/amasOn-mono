#!/usr/bin/env bash
# Runs on each VM every 2 minutes (amason-update.timer, see cloud-init.yaml),
# after the bootstrap copies this folder from the "deploy" image. It brings
# the VM to the release its environment tag points to.
# pipefail: a failed oci call must not hide behind base64's success.
set -euo pipefail
# shellcheck source=/dev/null # Written by cloud-init.
. /etc/amason.env
cd /opt/amason
umask 077

# One secret of this environment, read from OCI Vault with the VM's instance
# principal. The policy only lets each VM read amason-<its environment>-*.
secret() {
	oci secrets secret-bundle get-secret-bundle-by-name \
		--auth instance_principal \
		--vault-id "$VAULT_OCID" \
		--secret-name "amason-$AMASON_ENV-$1" \
		--query 'data."secret-bundle-content".content' \
		--raw-output | base64 -d
}

required_secret() {
	if ! value=$(secret "$1") || [ -z "$value" ]; then
		echo "Could not read amason-$AMASON_ENV-$1: create it in the amason vault (docs/deployment.md)" >&2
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

# The public IP (reserved, so it does not change) is not in the instance
# metadata, so it is asked once and kept.
[ -s public-ip ] || curl -fsS https://checkip.amazonaws.com | tr -d '[:space:]' > public-ip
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
	profiles=
	if [ -n "$simulator_token" ]; then
		profiles=simulator
		echo "SIMULATOR_TOKEN=$(esc "$simulator_token")"
	fi
	# The documents' FTPS server tells outside clients to connect here.
	echo "FTP_PUBLIC_IP=$public_ip"
	[ -z "$profiles" ] || echo "COMPOSE_PROFILES=$profiles"
} | write_if_changed .env

{
	echo "DATABASE_URL=$(esc "$database_url")"
	echo "JWT_SECRET=$(esc "$jwt_secret")"
} | write_if_changed api.env

compose() { docker compose -f docker-compose.prod.yml "$@"; }
# The API, the files service and the FTPS server run as the image's nonroot
# user (65532) and share the documents volume. The old vsftpd server (#143)
# gave every file to its own account: hand them back once.
documents_dir=$(docker volume inspect -f '{{.Mountpoint}}' amason_documents 2> /dev/null || true)
if [ -n "$documents_dir" ] && [ -n "$(find "$documents_dir" ! -uid 65532 -print -quit)" ]; then
	chown -R 65532:65532 "$documents_dir"
fi
# Mounted by the FTPS server before Caddy has a certificate: it waits for it.
mkdir -p ftp-tls
chown 65532:65532 ftp-tls

compose pull --quiet
compose up -d --remove-orphans
# Same as update-gcp.sh: a changed Caddyfile only reaches a new container.
caddyfile_hash=$(sha256sum < Caddyfile | cut -d' ' -f1)
if [ "$(cat caddyfile-hash 2> /dev/null)" != "$caddyfile_hash" ]; then
	compose up -d --force-recreate caddy
	printf '%s\n' "$caddyfile_hash" > caddyfile-hash
fi
# The FTPS server uses Caddy's Let's Encrypt certificate for SITE_ADDRESS, so
# FileZilla trusts it. Caddy keeps it readable only by root: copy it for the
# server's user. The key goes first, because the server restarts itself as
# soon as the certificate changes (renewals) and must find the matching key.
certificate=$(compose exec -T caddy find /data/caddy/certificates -type f -name "$site_address.crt" 2> /dev/null | head -n 1 || true)
# Read both before writing, so a failed read never leaves an empty file.
if [ -n "$certificate" ] &&
	tls_key=$(compose exec -T caddy cat "${certificate%.crt}.key") &&
	tls_cert=$(compose exec -T caddy cat "$certificate") &&
	[ -n "$tls_key" ] && [ -n "$tls_cert" ]; then
	printf '%s\n' "$tls_key" | write_if_changed ftp-tls/key.pem
	printf '%s\n' "$tls_cert" | write_if_changed ftp-tls/cert.pem
	chown 65532:65532 ftp-tls/key.pem ftp-tls/cert.pem
fi
docker image prune -f > /dev/null
