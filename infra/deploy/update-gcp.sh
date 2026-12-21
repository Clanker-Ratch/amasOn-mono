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
# Public mail domain of this environment (ADR 0011): amas0n.me for prod,
# dev.amas0n.me for dev. Empty: the API keeps using the Gmail secrets.
MAIL_DOMAIN=$(setting amason-mail-domain "${MAIL_DOMAIN:-}")
# Every environment's mail domain ("dev=dev.amas0n.me prod=amas0n.me"): the VM
# that hosts the server serves them all.
MAIL_DOMAINS=$(setting amason-mail-domains "${MAIL_DOMAINS:-}")
[ -n "$MAIL_DOMAINS" ] || [ -z "$MAIL_DOMAIN" ] || MAIL_DOMAINS="$AMASON_ENV=$MAIL_DOMAIN"
# Domain of the employees' addresses in the database: <name>@<this> sends and
# receives as <name>@$MAIL_DOMAIN. The database itself is not changed.
MAIL_INTERNAL_DOMAIN=$(setting amason-mail-internal-domain "${MAIL_INTERNAL_DOMAIN:-amason.com}")
# Redsys terminal of this environment, "<merchant code> <terminal>". Empty
# (prod, or a VM created before the key existed): payments stay off.
REDSYS_TERMINAL=$(setting amason-redsys-terminal "")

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

# Optional: external mail through the project's Gmail account, sent over
# SMTP and read over IMAP. Both secrets are needed; without them the API
# starts with external mail switched off.
mail_address=$(secret mail-address 2> /dev/null || true)
mail_password=$(secret mail-password 2> /dev/null || true)
# Own mail server (ADR 0011). One environment runs it (amason-mail-server-env,
# prod); the others use it over TLS, from the same domain. Both need the mail
# domain (instance metadata) and the Resend key, the only secret made by hand.
# The admin password is made here on the first run and kept in a file of the
# VM: it lives and dies with the mail data volume.
# The mailbox passwords are not stored anywhere: each is an HMAC of the mailbox
# name keyed with the Resend key, which every environment holds, so the server
# creates the mailboxes of the other environments and each one finds its own
# password without anyone copying it.
MAIL_SERVER_ENV=$(setting amason-mail-server-env "$AMASON_ENV")
own_mail=false
remote_mail=false
resend_api_key=$(secret resend-api-key 2> /dev/null || true)
# Optional: payments only work with the terminal and its key. The API refuses
# to start with only some of the Redsys variables, so all four are written
# together or none.
redsys_signing_key=$(secret redsys-signing-key 2> /dev/null || true)
read -r redsys_merchant redsys_terminal _ <<< "$REDSYS_TERMINAL" || true
redsys_ready=false
if [ -n "${redsys_merchant:-}" ] && [ -n "${redsys_terminal:-}" ] && [ -n "$redsys_signing_key" ]; then
	redsys_ready=true
fi
mailbox_password() {
	printf 'mailbox:%s' "$1" | openssl dgst -sha256 -hmac "$resend_api_key" -binary |
		base64 | tr -d '/+=\n' | cut -c1-32
}
# What the mail server signs its allowlist check with (#552), made the same
# way from the environment's name: the server knows every environment's and
# each API only its own.
mail_hook_secret() {
	printf 'mail-hook:%s' "$1" | openssl dgst -sha256 -hmac "$resend_api_key" -binary |
		base64 | tr -d '/+=\n' | cut -c1-40
}
if [ -n "$MAIL_DOMAIN" ] && [ -n "$resend_api_key" ]; then
	if [ "$MAIL_SERVER_ENV" = "$AMASON_ENV" ]; then
		own_mail=true
		[ -s mail-admin-password ] || openssl rand -base64 33 | tr -d '/+=\n' > mail-admin-password
		mail_admin_password=$(cat mail-admin-password)
	else
		remote_mail=true
	fi
fi
# Mailbox of this environment, wherever the server runs: amason in prod and
# amason-<env> elsewhere, each in its environment's domain (the server creates
# them all, see mail/render-plan.py). Every address of that domain lands in it.
mailbox_name=amason
[ "$AMASON_ENV" = prod ] || mailbox_name=amason-$AMASON_ENV
mailbox_secret=
if $own_mail || $remote_mail; then mailbox_secret=$(mailbox_password "$mailbox_name"); fi

# Optional: Cloudflare API token (Zone:Read and DNS:Edit on the zone of the
# own domain only). With it the VM keeps the domain's DNS records pointing at
# its IP; without it they are created by hand (docs/deployment.md).
cloudflare_token=$(secret cloudflare-token 2> /dev/null || true)
# Stalwart publishes its DNS records and gets its certificates through it.
[ -n "$cloudflare_token" ] || own_mail=false
# The server's host name stays the same wherever it runs (MX, certificate).
mail_hostname=$(setting amason-mail-hostname "mail.$MAIL_DOMAIN")
# Written after the first plan was applied: until then the API keeps Gmail.
mail_ready=false
if $own_mail && [ -f mail-bootstrapped ]; then mail_ready=true; fi
mail_server_ip=
if $remote_mail; then
	# The server's VM by its internal name: traffic stays inside the VPC, which
	# Google lets through the submission port that it blocks to the internet.
	project=$(curl -fsS -H 'Metadata-Flavor: Google' http://metadata.google.internal/computeMetadata/v1/project/project-id || true)
	zone=$(curl -fsS -H 'Metadata-Flavor: Google' http://metadata.google.internal/computeMetadata/v1/instance/zone | awk -F/ '{print $NF}' || true)
	mail_server_ip=$(getent ahostsv4 "amason-$MAIL_SERVER_ENV.$zone.c.$project.internal" | awk 'NR==1{print $1}' || true)
	# Until the server answers on IMAP the API keeps Gmail.
	if [ -n "$mail_server_ip" ] && timeout 5 bash -c "exec 3<>/dev/tcp/$mail_server_ip/993" 2> /dev/null; then
		mail_ready=true
	fi
fi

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

# Id of the Cloudflare zone that holds $1: the zone may be the name itself or
# any parent of it (amas0n.me, or example.co.uk for www.example.co.uk), so each
# suffix is asked for, longest first. Nothing is guessed from the name.
cloudflare_zone_id() {
	candidate=$1
	while [ "${candidate#*.}" != "$candidate" ]; do
		id=$(cloudflare GET "/zones?name=$candidate" | first_result_id)
		if [ -n "$id" ]; then printf '%s' "$id"; return 0; fi
		candidate=${candidate#*.}
	done
	return 1
}

# Mail domains alone, from "env=domain" pairs.
mail_domain_names() {
	for pair in $MAIL_DOMAINS; do printf '%s\n' "${pair#*=}"; done
}

# Name of the Cloudflare zone that holds $1, found like cloudflare_zone_id.
cloudflare_zone_name() {
	candidate=$1
	while [ "${candidate#*.}" != "$candidate" ]; do
		if [ -n "$(cloudflare GET "/zones?name=$candidate" | first_result_id)" ]; then
			printf '%s' "$candidate"
			return 0
		fi
		candidate=${candidate#*.}
	done
	return 1
}

# A records to keep: the site and its wildcard (the area hostnames) and, on the
# VM that hosts the mail server, the mail host name. The mail record is a name
# of its own, so it wins over the wildcard of another environment and moves
# with the server when mail_server_env changes.
dns_names=
[ -z "$SITE_DOMAIN" ] || dns_names="$SITE_DOMAIN *.$SITE_DOMAIN"
! $own_mail || dns_names="$dns_names $mail_hostname"
if [ -n "$dns_names" ] && [ -n "$cloudflare_token" ]; then
	# Once per set of names and IP. A failure must not stop the deploy: it is tried again on
	# the next run, because the state is only saved when everything worked.
	dns_state="$dns_names $public_ip"
	if [ "$(cat cloudflare-dns 2> /dev/null)" != "$dns_state" ]; then
		if (
			# $dns_names holds "*.<domain>": no file name expansion.
			set -f
			zone_id=$(cloudflare_zone_id "${SITE_DOMAIN:-$MAIL_DOMAIN}")
			[ -n "$zone_id" ]
			for name in $dns_names; do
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
			echo "Cloudflare did not accept the DNS update for $dns_names: check amason-$AMASON_ENV-cloudflare-token (Zone:Read and DNS:Edit)." >&2
		fi
	fi
fi

# Mail records of the domain (MX, SPF, DMARC, TLS-RPT, SRV), on the VM that
# hosts the server: mail/dns.py writes them and removes the ones Stalwart must
# not publish here. Once per domain, host name and version of the script; a
# failure is retried on the next run and does not stop the deploy.
if $own_mail; then
	mail_dns_state="$MAIL_DOMAINS $mail_hostname $(sha256sum < mail/dns.py | cut -d' ' -f1)"
	if [ "$(cat mail-dns 2> /dev/null)" != "$mail_dns_state" ]; then
		zone_id=$(cloudflare_zone_id "$mail_hostname" 2> /dev/null || true)
		# shellcheck disable=SC2046 # one argument per domain
		if [ -n "$zone_id" ] && printf '%s\n' "$cloudflare_token" |
			python3 mail/dns.py "$zone_id" "$mail_hostname" $(mail_domain_names) 2> /dev/null; then
			echo "$mail_dns_state" > mail-dns
		else
			echo "Cloudflare did not accept the mail records of $MAIL_DOMAINS: check amason-$AMASON_ENV-cloudflare-token (Zone:Read and DNS:Edit)." >&2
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
	# The documents' FTPS server tells outside clients to connect here.
	echo "FTP_PUBLIC_IP=$public_ip"
	if $own_mail; then
		profiles=${profiles:+$profiles,}mail
		echo "MAIL_HOSTNAME=$mail_hostname"
		echo "MAIL_ADMIN_PASSWORD=$(esc "$mail_admin_password")"
	fi
	if $remote_mail && [ -n "$mail_server_ip" ]; then
		# The API reaches the server by its public name (the certificate), which
		# this maps to the internal address.
		echo "MAIL_REMOTE_HOST=$mail_hostname"
		echo "MAIL_SERVER_IP=$mail_server_ip"
	fi
	if [ "$auth_split" != off ]; then
		profiles=${profiles:+$profiles,}auth
		echo "AUTH_SERVICE_MODE=bridge"
		if [ "$auth_split" = on ]; then
			echo "AUTH_UPSTREAM=auth-service:3000"
		fi
	fi
	[ -z "$profiles" ] || echo "COMPOSE_PROFILES=$profiles"
	# Services the monitoring checks: the ones this environment runs.
	monitoring_targets=api=http://api:3000/health
	[ "$auth_split" = off ] || monitoring_targets=$monitoring_targets,auth-service=http://auth-service:3000/health
	echo "MONITORING_TARGETS=$monitoring_targets"
} | write_if_changed .env

{
	echo "DATABASE_URL=$(esc "$database_url")"
	echo "JWT_SECRET=$(esc "$jwt_secret")"
	if $mail_ready; then
		# The own server. The API reaches it by its public host name, which the
		# Compose network resolves to the container, so the certificate matches.
		mailbox=$mailbox_name@$MAIL_DOMAIN
		echo "MAIL_SMTP_HOST=$mail_hostname"
		echo "MAIL_SMTP_PORT=587"
		echo "MAIL_SMTP_USERNAME=$mailbox"
		echo "MAIL_SMTP_PASSWORD=$(esc "$mailbox_secret")"
		echo "MAIL_ACCOUNT_ADDRESS=$mailbox"
		echo "MAIL_IMAP_HOST=$mail_hostname"
		echo "MAIL_IMAP_PORT=993"
		echo "MAIL_IMAP_USERNAME=$mailbox"
		echo "MAIL_IMAP_PASSWORD=$(esc "$mailbox_secret")"
		# <name>@$MAIL_DOMAIN is the employee <name>@$MAIL_INTERNAL_DOMAIN.
		echo "MAIL_INTERNAL_DOMAIN=$MAIL_INTERNAL_DOMAIN"
		echo "MAIL_PUBLIC_DOMAIN=$MAIL_DOMAIN"
		# The server writes its own host name in Authentication-Results.
		echo "MAIL_VERIFIER=$mail_hostname"
		# Each employee has a mailbox of their own, which the API creates with
		# the server's API (HTTPS; 8443 on the hosting VM for the other one) and
		# gives the employee's login password hash (#551).
		if $remote_mail; then
			echo "MAIL_ADMIN_URL=https://$mail_hostname:8443"
		else
			echo "MAIL_ADMIN_URL=https://$mail_hostname"
		fi
		echo "MAIL_SUBMISSION_PORT=587"
		echo "MAIL_HOOK_SECRET=$(mail_hook_secret "$AMASON_ENV")"
	elif [ -n "$mail_address" ] && [ -n "$mail_password" ]; then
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
	if $redsys_ready; then
		# Redsys sends the customer back and posts its notification to the
		# public name the site is served on.
		echo "REDSYS_MERCHANT_CODE=$(esc "$redsys_merchant")"
		echo "REDSYS_TERMINAL=$(esc "$redsys_terminal")"
		echo "REDSYS_SIGNING_KEY=$(esc "$redsys_signing_key")"
		echo "REDSYS_PUBLIC_ORIGIN=https://$site_address"
	fi
	if [ "$auth_split" != off ]; then
		echo "NATS_URL=nats://nats:4222"
		echo "NATS_ENV=$AMASON_ENV"
		echo "AUTH_JETSTREAM_REGISTRATION=true"
	fi
} | write_if_changed api.env

# Environment of the mail server. Always written, even when empty, so Compose
# finds the file. Secrets stay here: the plan only names them.
{
	if $own_mail; then
		echo "CLOUDFLARE_TOKEN=$(esc "$cloudflare_token")"
		echo "RESEND_API_KEY=$(esc "$resend_api_key")"
	fi
} | write_if_changed mail.env
# The administrator exists only in recovery mode, where the plan is applied
# (see run_mail_plan): the running server has no account with that power.
{
	if $own_mail; then
		echo "STALWART_RECOVERY_ADMIN=admin:$(esc "$mail_admin_password")"
	fi
} | write_if_changed mail-recovery.env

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

compose() { docker compose -f docker-compose.prod.yml "$@"; }

# Waits until the recovery server answers its health check (at most a minute).
wait_mail_recovery() {
	for _ in $(seq 30); do
		id=$(compose --profile mail-bootstrap ps -q mail-recovery)
		[ -n "$id" ] && [ "$(docker inspect -f '{{.State.Health.Status}}' "$id" 2> /dev/null)" = healthy ] && return 0
		sleep 2
	done
	return 1
}

# Renders the plan of the mail server and applies it once with stalwart-cli,
# which is idempotent. No retry here: a plan the server rejects would be
# rejected again, and mail is stopped while it runs.
# The rendered file holds the mailbox passwords: it is deleted right after.
apply_mail_plan() {
	zone=$(cloudflare_zone_name "$mail_hostname") || return 1
	passwords={
	for pair in $MAIL_DOMAINS; do
		env=${pair%%=*}
		name=amason
		[ "$env" = prod ] || name=amason-$env
		passwords="$passwords\"$env\":\"$(mailbox_password "$name")\","
	done
	passwords="${passwords%,}}"
	hook_secrets={
	for pair in $MAIL_DOMAINS; do
		hook_secrets="$hook_secrets\"${pair%%=*}\":\"$(mail_hook_secret "${pair%%=*}")\","
	done
	hook_secrets="${hook_secrets%,}}"
	# shellcheck disable=SC2086 # one argument per environment
	MAIL_PASSWORDS=$passwords MAIL_HOOK_SECRETS=$hook_secrets python3 mail/render-plan.py "$zone" "$mail_hostname" $MAIL_DOMAINS > mail/plan.ndjson || { rm -f mail/plan.ndjson; return 1; }
	# The CLI container runs as another user and must read it.
	chmod 644 mail/plan.ndjson
	status=0
	compose --profile mail-setup run --rm -T mail-setup apply --file /work/plan.ndjson || status=$?
	rm -f mail/plan.ndjson
	return "$status"
}

# The plan is applied again when its template or a value changes (the mailbox
# password is part of the hash).
mail_plan_hash() {
	printf '%s %s %s %s' "$(sha256sum < mail/render-plan.py)" "$MAIL_DOMAINS" "$mail_hostname" "$resend_api_key" |
		sha256sum | cut -d' ' -f1
}

# Backoff after a failed plan: 10 minutes after the first failure, doubling up
# to 6 hours, so a broken plan does not stop mail every 2 minutes. A new plan
# (another hash) is tried at once. mail-plan-retry holds "<hash> <failures>
# <epoch of the next try>".
mail_plan_due() {
	read -r failed_hash failures next_try < mail-plan-retry 2> /dev/null || return 0
	[ "$failed_hash" != "$(mail_plan_hash)" ] || [ "$(date +%s)" -ge "$next_try" ]
}
note_mail_plan_failure() {
	read -r failed_hash failures _ < mail-plan-retry 2> /dev/null || failures=0
	[ "${failed_hash:-}" = "$(mail_plan_hash)" ] || failures=0
	failures=$((failures + 1))
	delay=$((600 * (1 << (failures > 6 ? 6 : failures - 1))))
	[ "$delay" -le 21600 ] || delay=21600
	echo "$(mail_plan_hash) $failures $(($(date +%s) + delay))" > mail-plan-retry
	echo "Could not apply the mail server plan (failure $failures): next try in $((delay / 60)) min. See docker compose logs mail-recovery" >&2
}

# Applies the plan with the mail server in recovery mode (the only mode that
# takes it, and the only one with an administrator), then starts the server
# normally. Mail is down for those seconds, which only happens on the first
# start and when the plan changes. A failure must not stop the deploy, and
# until the first success the API keeps Gmail.
run_mail_plan() {
	compose stop mail 2> /dev/null || true
	compose --profile mail-bootstrap up -d mail-recovery
	if wait_mail_recovery && apply_mail_plan; then
		touch mail-bootstrapped
		mail_plan_hash > mail-plan-hash
		rm -f mail-plan-retry
	else
		note_mail_plan_failure
	fi
	compose --profile mail-bootstrap stop mail-recovery
}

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
if $own_mail && [ "$(cat mail-plan-hash 2> /dev/null)" != "$(mail_plan_hash)" ] && mail_plan_due; then
	run_mail_plan
fi
compose up -d --remove-orphans
# Caddy reads its Caddyfile only when it starts, and Compose does not recreate
# a container whose mounted file changed (a single-file bind mount may even
# keep the old copy). Recreate Caddy when the file differs from the one it
# was started with, so a new header or host reaches the server.
caddyfile_hash=$(sha256sum < Caddyfile | cut -d' ' -f1)
if [ "$(cat caddyfile-hash 2> /dev/null)" != "$caddyfile_hash" ]; then
	compose up -d --force-recreate caddy
	printf '%s\n' "$caddyfile_hash" > caddyfile-hash
fi
if $own_mail; then
	# Compose recreates a container whose image or environment changed, but a
	# container it stopped by hand can be started again as it was. Make sure the
	# running mail server is the pinned image and has no recovery administrator.
	id=$(compose ps -q mail)
	want=$(compose config --images mail 2> /dev/null | head -n 1)
	if [ -n "$id" ] && [ -n "$want" ] && { [ "$(docker inspect -f '{{.Config.Image}}' "$id")" != "$want" ] ||
		docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' "$id" | grep -q '^STALWART_RECOVERY_ADMIN='; }; then
		compose up -d --force-recreate mail
	fi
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
