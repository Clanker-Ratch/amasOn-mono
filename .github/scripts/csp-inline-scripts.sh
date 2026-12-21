#!/usr/bin/env bash
# Checks that every inline <script> of the built web is allowed by the
# Content-Security-Policy of infra/deploy/Caddyfile. The policy allows inline
# scripts only by their SHA-256 hash, so an Angular update that changes the
# script would otherwise leave the deployed page without its stylesheet.
#
# Usage: csp-inline-scripts.sh [dist folder] [Caddyfile]
set -euo pipefail

root=$(git rev-parse --show-toplevel)
dist=${1:-$root/web/dist}
caddyfile=${2:-$root/infra/deploy/Caddyfile}

pages=$(find "$dist" -name '*.html')
if [ -z "$pages" ]; then
  echo "No HTML pages under $dist: build the web first." >&2
  exit 1
fi

policy=$(grep -o 'Content-Security-Policy "[^"]*"' "$caddyfile" || true)
if [ -z "$policy" ]; then
  echo "No Content-Security-Policy in $caddyfile." >&2
  exit 1
fi

failed=0
for page in $pages; do
  # Python is on every GitHub runner and parses the HTML more safely than sed.
  hashes=$(python3 -I - "$page" <<'PY'
import base64, hashlib, re, sys
html = open(sys.argv[1], encoding="utf-8").read()
for body in re.findall(r"<script(?![^>]*\bsrc=)[^>]*>(.*?)</script>", html, re.S):
    digest = hashlib.sha256(body.encode("utf-8")).digest()
    print("'sha256-" + base64.b64encode(digest).decode() + "'")
PY
)
  for hash in $hashes; do
    if [[ "$policy" != *"$hash"* ]]; then
      echo "::error file=infra/deploy/Caddyfile::$page has an inline script whose hash $hash is not in the Content-Security-Policy."
      failed=1
    fi
  done
done

if [ "$failed" -ne 0 ]; then
  echo "Add the new hash to script-src in infra/deploy/Caddyfile (and remove the old one)." >&2
  exit 1
fi
echo "Every inline script of $(echo "$pages" | wc -l) pages is allowed by the CSP."
