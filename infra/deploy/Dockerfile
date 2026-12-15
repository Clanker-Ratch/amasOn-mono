# The "deploy" bundle: the files a VM needs to run its environment. The VM
# copies them out of this image (see amason-update in cloud-init.yaml), so the
# Compose file follows the same dev/prod tags and approval as the app images.
FROM alpine:3
COPY docker-compose.prod.yml Caddyfile update.sh dev.env prod.env /deploy/
