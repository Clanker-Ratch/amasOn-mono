#!/usr/bin/env python3
"""Renders plan.ndjson.tpl for stalwart-cli apply.

Usage: render-plan.py <domain> <hostname> < plan.ndjson.tpl > plan.ndjson
The mailbox passwords come from MAIL_PASSWORD and MAIL_PASSWORD_DEV, so they
are never arguments (those show up in the process list). Every value is
JSON-escaped, so a password with quotes or backslashes cannot break a line.
Other secrets (Cloudflare token, Resend key) are not in the plan: Stalwart
reads them from its own environment (EnvironmentVariable values).
"""
import json
import os
import sys


def escaped(value: str) -> str:
    # json.dumps adds the quotes the template already has.
    return json.dumps(value)[1:-1]


domain, hostname = sys.argv[1:3]
tokens = {
    "@@DOMAIN@@": domain,
    "@@HOSTNAME@@": hostname,
    "@@MAIL_PASSWORD@@": os.environ["MAIL_PASSWORD"],
    "@@MAIL_PASSWORD_DEV@@": os.environ["MAIL_PASSWORD_DEV"],
}
text = sys.stdin.read()
for token, value in tokens.items():
    text = text.replace(token, escaped(value))
# Every line must still be valid JSON: fail here, not in the server.
for number, line in enumerate(text.splitlines(), 1):
    if line.strip():
        json.loads(line)
sys.stdout.write(text)
