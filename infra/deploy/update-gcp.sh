#!/usr/bin/env bash
# GCP variant of update.sh: same steps, but the secrets come from
# Secret Manager and the public IP from the metadata server. Like update.sh, it
# reaches the VM in the "deploy" image, which runs it every 2 minutes.
# pipefail: a failed gcloud call must not hide behind another command.
set -euo pipefail
# The google-cloud-cli snap lives in /snap/bin, which systemd leaves out.
PATH="$PATH:/snap/bin"
# shellcheck source=/dev/null # Written by cloud-init.
. /etc/amason.env
cd /opt/amason
umask 077

# Settings that are not secret come from the instance metadata, which
# Terraform updates in place: /etc/amason.env is written once, on the first
# boot, so a change there would only reach a recreated VM. A key the VM does
# not have (it was created before these keys existed) keeps the value of
# /etc/amason.env. A key that is there but empty is a real value (no DuckDNS
# name), so it is not replaced.
metadata_url=http://metadata.google.internal/computeMetadata/v1/instance/attributes
setting() {
	# $1 is the metadata key, $2 the current value. curl -f makes a 404 fail.
	curl -fsS -H 'Metadata-Flavor: Google' "$metadata_url/$1" 2> /dev/null || printf '%s' "$2"
}
IMAGE_PREFIX=$(setting amason-image-prefix "$IMAGE_PREFIX")
DUCKDNS_SUBDOMAIN=$(setting amason-duckdns-subdomain "${DUCKDNS_SUBDOMAIN:-}")
# Own domain of the environment (amas0n.me for prod, dev.amas0n.me for dev).
# Empty keeps the DuckDNS and sslip.io names only.
SITE_DOMAIN=$(setting amason-domain "${SITE_DOMAIN:-}")

# The updater and its timer are files of this bundle too: install the ones
# that changed, so even they never need the VM to be recreated or opened.
# Replaced by rename, so the updater that is running this script is not
# rewritten under its feet.
vm_files_changed=false
install_if_changed() {
	if ! cmp -s "$1" "$2"; then
		install -m "$3" "$1" "$2.new"
		mv "$2.new" "$2"
		vm_files_changed=true
	fi
}
install_if_changed gcp-vm/amason-update /usr/local/bin/amason-update 0755
install_if_changed gcp-vm/amason-update.service /etc/systemd/system/amason-update.service 0644
install_if_changed gcp-vm/amason-update.timer /etc/systemd/system/amason-update.timer 0644
if $vm_files_changed; then
	systemctl daemon-reload
	systemctl restart amason-update.timer
fi

# One secret of this environment. The VM's service account can only read
# amason-<its environment>-* (see infra/gcp/main.tf).
secret() {
	gcloud secrets versions access latest --secret "amason-$AMASON_ENV-$1" --quiet
}

required_secret() {
	if ! value=$(secret "$1") || [ -z "$value" ]; then
		echo "Could not read amason-$AMASON_ENV-$1: add a value in Secret Manager (docs/deployment.md)" >&2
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
auth_split=$(setting amason-auth-split off)
case "$auth_split" in
	off) ;;
	# The database has one account for every service, so the auth service
	# reuses database-url.
	warmup|on) auth_database_url=$database_url ;;
	*) echo "Invalid amason-auth-split setting" >&2; exit 1 ;;
esac
# Optional: the simulator only runs when this secret exists.
simulator_token=$(secret simulator-token 2> /dev/null || true)
# Optional: the document FTP server only runs when this secret exists. Without
# it the API keeps documents on the local volume.
ftp_password=$(secret ftp-password 2> /dev/null || true)

# Optional: external mail through the project's Gmail account, sent over
# SMTP and read over IMAP. Both secrets are needed; without them the API
# starts with external mail switched off.
mail_address=$(secret mail-address 2> /dev/null || true)
mail_password=$(secret mail-password 2> /dev/null || true)
# Optional: Cloudflare API token (Zone:Read and DNS:Edit on the zone of the
# own domain only). With it the VM keeps the domain's DNS records pointing at
# its IP; without it they are created by hand (docs/deployment.md).
cloudflare_token=$(secret cloudflare-token 2> /dev/null || true)

# The public IP is static, so it is asked once and kept.
[ -s public-ip ] || curl -fsS -H 'Metadata-Flavor: Google' \
	http://metadata.google.internal/computeMetadata/v1/instance/network-interfaces/0/access-configs/0/external-ip > public-ip
public_ip=$(cat public-ip)
duckdns_token=$(secret duckdns-token 2> /dev/null || true)

if [ -n "${DUCKDNS_SUBDOMAIN:-}" ] && [ -n "$duckdns_token" ]; then
	# Point the DuckDNS name at this VM, once per IP. The URL holding the token
	# goes through stdin (-K -), so it never shows up in the process list.
	# duckdns-ip remembers the name and the IP that DuckDNS accepted, so a
	# renamed subdomain is sent again even when the IP is the same.
	duckdns_state="$DUCKDNS_SUBDOMAIN $public_ip"
	if [ "$(cat duckdns-ip 2> /dev/null)" != "$duckdns_state" ]; then
		# A DuckDNS failure must not stop the deploy: the app is still served
		# on its sslip.io name, and the next run tries again because the name and
		# the IP are only remembered once DuckDNS accepts them.
		answer=$(printf 'url = "https://www.duckdns.org/update?domains=%s&token=%s&ip=%s"\n' \
			"$DUCKDNS_SUBDOMAIN" "$duckdns_token" "$public_ip" | curl -fsS -K - 2> /dev/null || true)
		if [ "$answer" = "OK" ]; then
			echo "$duckdns_state" > duckdns-ip
		else
			echo "DuckDNS did not accept the update: check the subdomain $DUCKDNS_SUBDOMAIN and amason-$AMASON_ENV-duckdns-token. Serving the sslip.io name only." >&2
		fi
	fi
	# The name is served only once DuckDNS points it at this IP.
	[ "$(cat duckdns-ip 2> /dev/null)" != "$duckdns_state" ] || site_address="$DUCKDNS_SUBDOMAIN.duckdns.org"
fi
# sslip.io resolves 1-2-3-4.sslip.io to 1.2.3.4: HTTPS without owning a domain.
# It is always served, so the site survives losing or changing the other names.
sslip_address="$(tr . - < public-ip).sslip.io"
site_address=${site_address:-$sslip_address}
site_addresses=$site_address
[ "$site_address" = "$sslip_address" ] || site_addresses="$site_addresses, $sslip_address"

# Calls the Cloudflare API. The token goes through stdin (-K -), so it never
# shows up in the process list. $1 is the method, $2 the path, $3 the JSON body.
cloudflare() {
	printf 'header = "Authorization: Bearer %s"\n' "$cloudflare_token" |
		curl -fsS --max-time 20 -K - -X "$1" -H 'Content-Type: application/json' \
			${3:+--data "$3"} "https://api.cloudflare.com/client/v4$2"
}
# Reads one field of a JSON answer: the first result's id, or "" when empty.
first_result_id() {
	python3 -c 'import json,sys; r=json.load(sys.stdin)["result"]; print(r[0]["id"] if r else "")'
}

if [ -n "$SITE_DOMAIN" ] && [ -n "$cloudflare_token" ]; then
	# A records for the domain and its wildcard (the area hostnames), once per
	# domain and IP. A failure must not stop the deploy: it is tried again on
	# the next run, because the state is only saved when everything worked.
	dns_state="$SITE_DOMAIN $public_ip"
	if [ "$(cat cloudflare-dns 2> /dev/null)" != "$dns_state" ]; then
		if (
			zone_id=$(cloudflare GET "/zones?name=$(echo "$SITE_DOMAIN" | awk -F. '{print $(NF-1)"."$NF}')" | first_result_id)
			[ -n "$zone_id" ]
			for name in "$SITE_DOMAIN" "*.$SITE_DOMAIN"; do
				# DNS only (not proxied): Caddy needs to see the visitor and to
				# answer the Let's Encrypt challenge itself.
				body=$(printf '{"type":"A","name":"%s","content":"%s","ttl":300,"proxied":false}' "$name" "$public_ip")
				record_id=$(cloudflare GET "/zones/$zone_id/dns_records?type=A&name=$name" | first_result_id)
				if [ -n "$record_id" ]; then
					cloudflare PUT "/zones/$zone_id/dns_records/$record_id" "$body" > /dev/null
				else
					cloudflare POST "/zones/$zone_id/dns_records" "$body" > /dev/null
				fi
			done
		) 2> /dev/null; then
			echo "$dns_state" > cloudflare-dns
		else
			echo "Cloudflare did not accept the DNS update for $SITE_DOMAIN: check amason-$AMASON_ENV-cloudflare-token (Zone:Read and DNS:Edit)." >&2
		fi
	fi
fi

if [ -n "$SITE_DOMAIN" ]; then
	# Caddy only asks Let's Encrypt for the domain once its DNS points at this
	# VM: before that the challenge would fail and count against the rate limits.
	if getent ahostsv4 "$SITE_DOMAIN" | awk '{print $1}' | grep -qx "$public_ip"; then
		case ", $site_addresses, " in
			*", $SITE_DOMAIN, "*) ;;
			*) site_addresses="$SITE_DOMAIN, $site_addresses" ;;
		esac
		# It becomes the main name (area hostnames, FTPS certificate) only when
		# Caddy already serves it with a valid certificate, so the FTP server
		# never waits for a certificate that does not exist yet.
		if curl -fsS -o /dev/null --max-time 10 "https://$SITE_DOMAIN/" 2> /dev/null; then
			site_address=$SITE_DOMAIN
		fi
	fi
fi

{
	echo "IMAGE_PREFIX=$IMAGE_PREFIX"
	echo "IMAGE_TAG=$AMASON_ENV"
	# SITE_ADDRESS is the name the FTPS server's certificate is issued for.
	echo "SITE_ADDRESS=$site_address"
	echo "SITE_ADDRESSES=$site_addresses"
	# https://<ip> works too, with a short-lived Let's Encrypt IP certificate.
	echo "IP_ADDRESS=$public_ip"
	profiles=
	if [ -n "$simulator_token" ]; then
		profiles=simulator
		echo "SIMULATOR_TOKEN=$(esc "$simulator_token")"
	fi
	if [ -n "$ftp_password" ]; then
		profiles=${profiles:+$profiles,}ftp
		echo "FTP_PASSWORD=$(esc "$ftp_password")"
		echo "FTP_PUBLIC_IP=$public_ip"
	fi
	if [ "$auth_split" != off ]; then
		profiles=${profiles:+$profiles,}auth
		echo "AUTH_SERVICE_MODE=bridge"
		if [ "$auth_split" = on ]; then
			echo "AUTH_UPSTREAM=auth-service:3000"
		fi
	fi
	[ -z "$profiles" ] || echo "COMPOSE_PROFILES=$profiles"
} | write_if_changed .env

{
	echo "DATABASE_URL=$(esc "$database_url")"
	echo "JWT_SECRET=$(esc "$jwt_secret")"
	if [ -n "$ftp_password" ]; then
		# The API reaches the FTP container by its service name and checks the
		# certificate against the public hostname it was issued for.
		echo "DOCUMENT_STORAGE_BACKEND=ftp"
		echo "DOCUMENT_FTP_HOST=ftp"
		echo "DOCUMENT_FTP_USERNAME=amason"
		echo "DOCUMENT_FTP_PASSWORD=$(esc "$ftp_password")"
		echo "DOCUMENT_FTP_TLS_NAME=$site_address"
	fi
	if [ -n "$mail_address" ] && [ -n "$mail_password" ]; then
		# Gmail needs the app password and the full address as user name.
		echo "MAIL_SMTP_HOST=smtp.gmail.com"
		echo "MAIL_SMTP_PORT=587"
		echo "MAIL_SMTP_USERNAME=$(esc "$mail_address")"
		echo "MAIL_SMTP_PASSWORD=$(esc "$mail_password")"
		echo "MAIL_ACCOUNT_ADDRESS=$(esc "$mail_address")"
		echo "MAIL_IMAP_HOST=imap.gmail.com"
		echo "MAIL_IMAP_USERNAME=$(esc "$mail_address")"
		echo "MAIL_IMAP_PASSWORD=$(esc "$mail_password")"
	fi
	if [ "$auth_split" != off ]; then
		echo "NATS_URL=nats://nats:4222"
		echo "NATS_ENV=$AMASON_ENV"
		echo "AUTH_JETSTREAM_REGISTRATION=true"
	fi
} | write_if_changed api.env

if [ "$auth_split" != off ]; then
	{
		echo "AUTH_DATABASE_URL=$(esc "$auth_database_url")"
		echo "JWT_SECRET=$(esc "$jwt_secret")"
		echo "NATS_URL=nats://nats:4222"
		echo "NATS_ENV=$AMASON_ENV"
	} | write_if_changed auth.env
elif [ -f auth.env ]; then
	rm -f auth.env
fi

docker compose -f docker-compose.prod.yml pull --quiet
docker compose -f docker-compose.prod.yml up -d --remove-orphans
docker image prune -f > /dev/null
