#!/usr/bin/env python3
"""Keeps the mail DNS records of the domain in Cloudflare.

Usage: dns.py <zone id> <mail host name> <domain>... < token
The Cloudflare token comes through stdin, so it never shows up in the process
list or the environment of another process.

Stalwart only publishes its DKIM keys (they rotate, so it must). Every other
mail record is written here, because Stalwart's own set does not fit this
deployment: it points at the container's host name until its settings are
applied, pins CAA to its own ACME account (which blocks the certificates Caddy
asks for), fixes DMARC at p=reject, and publishes autoconfig, MTA-STS, JMAP,
CalDAV, CardDAV and POP3 names for services that are not exposed here.

Each wanted record is created or replaced in place, and the records that
should not exist are deleted, so a run leaves the zone in the same state
whatever was there before. Records of other names or kinds are not touched.
"""
import json
import sys
import urllib.parse
import urllib.request

API = "https://api.cloudflare.com/client/v4"

zone_id, host, *domains = sys.argv[1:]
token = sys.stdin.readline().strip()


def call(method, path, body=None):
    request = urllib.request.Request(
        API + path,
        method=method,
        data=json.dumps(body).encode() if body is not None else None,
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
    )
    with urllib.request.urlopen(request, timeout=20) as answer:
        return json.load(answer)["result"]


def records(kind, name):
    query = urllib.parse.urlencode({"type": kind, "name": name, "per_page": 100})
    return call("GET", f"/zones/{zone_id}/dns_records?{query}")


def keep(kind, name, matches, body):
    """Leaves exactly one record of this kind and name that `matches` selects.

    The first match is replaced with `body` (only if it differs) and any other
    match is deleted; records the predicate does not select are left alone, so
    an apex TXT such as a site verification survives the SPF record.
    """
    body = {"type": kind, "name": name, "ttl": 300, **body}
    found = [r for r in records(kind, name) if matches(r)]
    if not found:
        call("POST", f"/zones/{zone_id}/dns_records", body)
        return
    first, *rest = found
    if any(first.get(k) != v for k, v in body.items() if k not in ("ttl", "name")):
        call("PUT", f"/zones/{zone_id}/dns_records/{first['id']}", body)
    for record in rest:
        call("DELETE", f"/zones/{zone_id}/dns_records/{record['id']}")


def remove(kind, name, matches=lambda record: True):
    for record in records(kind, name):
        if matches(record):
            call("DELETE", f"/zones/{zone_id}/dns_records/{record['id']}")


def txt_starting(prefix):
    # Cloudflare may return TXT content with or without the quotes.
    return lambda record: record["content"].strip('"').startswith(prefix)


everything = lambda record: True


def mail_domain(domain):
    report = f"mailto:postmaster@{domain}"
    keep("MX", domain, everything, {"content": host, "priority": 10})
    keep("TXT", domain, txt_starting("v=spf1"), {"content": '"v=spf1 mx -all"'})
    # p=none while SPF and DKIM are checked with real mail: the reports go to
    # postmaster. docs/deployment.md says when to move to p=quarantine.
    keep("TXT", f"_dmarc.{domain}", txt_starting("v=DMARC1"),
         {"content": f'"v=DMARC1; p=none; rua={report}"'})
    keep("TXT", f"_smtp._tls.{domain}", txt_starting("v=TLSRPTv1"),
         {"content": f'"v=TLSRPTv1; rua={report}"'})
    # Only the services the firewall opens: IMAP over TLS and submission
    # (implicit TLS on 465, STARTTLS on 587).
    for service, port in (("_imaps._tcp", 993), ("_submissions._tcp", 465), ("_submission._tcp", 587)):
        keep("SRV", f"{service}.{domain}", everything,
             {"data": {"priority": 0, "weight": 1, "port": port, "target": host}})

    # Left by Stalwart's first publication (see the module comment).
    remove("CAA", domain, lambda record: "accounturi=" in record["content"] or report in record["content"])
    for name in ("autoconfig", "autodiscover", "mta-sts", "ua-auto-config"):
        remove("CNAME", f"{name}.{domain}")
    for name in ("_mta-sts", "_ua-auto-config"):
        remove("TXT", f"{name}.{domain}")
    for service in ("_caldavs._tcp", "_carddavs._tcp", "_jmap._tcp", "_pop3s._tcp"):
        remove("SRV", f"{service}.{domain}")


for domain in domains:
    mail_domain(domain)
