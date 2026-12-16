#!/bin/sh
# Starts the document FTP server. Explicit FTPS reuses the Let's Encrypt
# certificate that Caddy keeps for SITE_ADDRESS, so FTP clients and the API
# trust it without a private CA. FTP_TLS=false serves plain FTP instead.
set -eu

: "${FTP_USERNAME:?}" "${FTP_PASSWORD:?}" "${FTP_PUBLIC_IP:?}" "${SITE_ADDRESS:?}"
FTP_TLS=${FTP_TLS:-true}
root=/srv/ftp
conf=/etc/vsftpd/vsftpd.conf

# The documents volume was written by the API (uid 65532) while it stored
# files on local disk: the FTP account takes it over, so those files stay.
if ! id "$FTP_USERNAME" > /dev/null 2>&1; then
	adduser -D -H -h "$root" -s /sbin/nologin "$FTP_USERNAME"
fi
printf '%s:%s\n' "$FTP_USERNAME" "$FTP_PASSWORD" | chpasswd > /dev/null
mkdir -p /etc/vsftpd /var/run/vsftpd/empty
echo "$FTP_USERNAME" > /etc/vsftpd/user_list
chown -R "$FTP_USERNAME:$FTP_USERNAME" "$root"
chmod 700 "$root"
# vsftpd's PAM file requires a shell listed here.
grep -qx /sbin/nologin /etc/shells || echo /sbin/nologin >> /etc/shells

cp /deploy/ftp/vsftpd.conf "$conf"
# Clients outside the VM are told to open data connections to the public IP.
# The API asks for EPSV, which only returns a port, so it reaches the
# container directly.
echo "pasv_address=$FTP_PUBLIC_IP" >> "$conf"

certificate=
if [ "$FTP_TLS" = true ]; then
	# Caddy stores it under /caddy/caddy/certificates/<issuer>/<host>/. On a
	# fresh VM it can take a minute to appear: wait for it instead of failing.
	while :; do
		certificate=$(find /caddy/caddy/certificates -type f -name "$SITE_ADDRESS.crt" 2> /dev/null | head -n 1)
		[ -n "$certificate" ] && break
		echo "Waiting for Caddy's certificate for $SITE_ADDRESS"
		sleep 10
	done
	cat >> "$conf" <<-CONF
		ssl_enable=YES
		rsa_cert_file=$certificate
		rsa_private_key_file=${certificate%.crt}.key
		allow_anon_ssl=NO
		force_local_logins_ssl=YES
		force_local_data_ssl=YES
		ssl_sslv2=NO
		ssl_sslv3=NO
		ssl_ciphers=HIGH
		require_ssl_reuse=NO
	CONF
else
	echo "ssl_enable=NO" >> "$conf"
fi

vsftpd "$conf" &
pid=$!
trap 'kill "$pid" 2> /dev/null' INT TERM

# Caddy renews the certificate about every 60 days. vsftpd does not reload
# it, so the container exits when it changes and Compose starts it again.
fingerprint() { [ -z "$certificate" ] || cksum < "$certificate"; }
loaded=$(fingerprint)
while kill -0 "$pid" 2> /dev/null; do
	sleep 300 &
	wait $! || true
	if [ "$(fingerprint)" != "$loaded" ]; then
		echo "Certificate renewed: restarting"
		kill "$pid" 2> /dev/null || true
	fi
done
wait "$pid"
