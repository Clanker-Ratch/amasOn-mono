# The "deploy" bundle: the files a VM needs to run its environment. The VM
# copies them out of this image (see amason-update in cloud-init.yaml), so the
# Compose file follows the same dev/prod tags and approval as the app images.
# The same image also runs the document FTP server (service "ftp" in the
# Compose file): it already follows those tags and is public in GHCR, so no
# extra image has to be built, released and made public.
FROM alpine:3
RUN apk add --no-cache vsftpd
COPY docker-compose.prod.yml Caddyfile update.sh update-gcp.sh dev.env prod.env /deploy/
COPY ftp/ /deploy/ftp/
COPY mail/ /deploy/mail/
COPY gcp-vm/ /deploy/gcp-vm/
