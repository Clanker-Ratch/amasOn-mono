#!/usr/bin/env python3
"""Writes the plan of the mail server for `stalwart-cli apply` (NDJSON).

Usage: render-plan.py <zone> <hostname> <env>=<domain>... > plan.ndjson

- <zone> is the Cloudflare zone that holds every mail domain (amas0n.me).
- <hostname> is the server's host name (mail.amas0n.me): MX, banner and the
  name its certificate covers. It must belong to one of the mail domains.
- Each <env>=<domain> is the public mail domain of an environment
  (prod=amas0n.me dev=dev.amas0n.me). dev and prod share the database, so
  each has its own domain and its own catch-all mailbox, which the API of
  that environment reads.

The mailbox passwords come as JSON in MAIL_PASSWORDS ({"prod": "...", ...}),
never as arguments (those show up in the process list). Other secrets
(Cloudflare token, Resend key) are not in the plan: Stalwart reads them from
its own environment (EnvironmentVariable values).

The objects are built as Python values and written with json.dumps, so no
value can break the plan. Stalwart writes list fields as objects keyed by
position ("0", "1", ...).
"""
import json
import os
import sys


def mailbox_name(env: str) -> str:
    # Same names as update-gcp.sh: amason in prod, amason-<env> elsewhere.
    return "amason" if env == "prod" else f"amason-{env}"


def upsert(kind: str, match_on: list, values: dict) -> dict:
    return {"@type": "upsert", "object": kind, "matchOn": match_on, "value": values}


def update(kind: str, value: dict) -> dict:
    return {"@type": "update", "object": kind, "value": value}


def plan(zone: str, hostname: str, domains: dict, passwords: dict) -> list:
    host_domains = [env for env, domain in domains.items() if hostname.endswith("." + domain)]
    if not host_domains:
        raise SystemExit(f"{hostname} is not under any mail domain: {sorted(domains.values())}")
    # The longest match is the domain the host name really belongs to.
    host_env = max(host_domains, key=lambda env: len(domains[env]))

    entries = [
        upsert("DnsServer", ["description"], {"dns": {
            "@type": "Cloudflare",
            "description": f"Cloudflare zone of {zone}",
            "secret": {"@type": "EnvironmentVariable", "variableName": "CLOUDFLARE_TOKEN"},
        }}),
        upsert("AcmeProvider", ["description"], {"acme": {
            "description": "Let's Encrypt with DNS-01",
            "contact": {f"postmaster@{domains[host_env]}": True},
            "challengeType": "Dns01",
        }}),
    ]

    domain_values = {}
    for env, domain in sorted(domains.items()):
        value = {
            "name": domain,
            "dkimManagement": {"@type": "Automatic"},
            # Stalwart only publishes DKIM (it rotates the keys); the VM
            # writes the other records (mail/dns.py).
            "dnsManagement": {"@type": "Automatic", "dnsServerId": "#dns", "publishRecords": {"dkim": True}},
            "subAddressing": {"@type": "Enabled"},
            "allowRelaying": False,
            "reportAddressUri": f"mailto:postmaster@{domain}",
            # Every address lands in the environment's mailbox; its API
            # delivers it to the employee with that name (or drops it).
            "catchAllAddress": f"{mailbox_name(env)}@{domain}",
        }
        if domain != zone:
            value["dnsManagement"]["origin"] = zone
        if env == host_env:
            # The server's certificate: its host name only. Caddy has its own.
            value["certificateManagement"] = {
                "@type": "Automatic",
                "acmeProviderId": "#acme",
                "subjectAlternativeNames": {hostname: True},
            }
        domain_values[f"dom-{env}"] = value
    entries.append(upsert("Domain", ["name"], domain_values))

    entries += [
        upsert("NetworkListener", ["name"], {"submission": {
            # Not among Stalwart's default listeners: the API sends here with
            # STARTTLS. Authentication is only offered over TLS (default).
            "name": "submission",
            "protocol": "smtp",
            "bind": {"[::]:587": True},
        }}),
        upsert("MtaRoute", ["name"], {"relay": {
            "@type": "Relay",
            "name": "relay",
            "description": "Resend, for mail to other domains",
            "host": "smtp.resend.com",
            "port": 587,
            "protocol": "smtp",
            "implicitTls": False,
            "auth": {
                "@type": "Basic",
                "username": "resend",
                "secret": {"@type": "EnvironmentVariable", "variableName": "RESEND_API_KEY"},
            },
        }}),
        update("MtaOutboundStrategy", {"route": {
            "else": "'relay'",
            "match": {"0": {"if": "is_local_domain(rcpt_domain)", "then": "'local'"}},
        }}),
        update("SystemSettings", {"defaultHostname": hostname, "defaultDomainId": f"#dom-{host_env}"}),
        # Ban an IP for a day after 10 failed logins in an hour (the default
        # allows 100 a day). Each session is also cut after 3 failures.
        update("Security", {"authBanRate": {"count": 10, "period": 3_600_000}, "authBanPeriod": 86_400_000}),
    ]

    accounts = {}
    for env, domain in sorted(domains.items()):
        accounts[f"mailbox-{env}"] = {
            "@type": "User",
            "name": mailbox_name(env),
            "domainId": f"#dom-{env}",
            "description": f"amasOn application mailbox of {env}",
            "credentials": {"0": {"@type": "Password", "secret": passwords[env]}},
            # DMARC and TLS reports stay in this mailbox, readable over IMAP.
            "aliases": {"0": {"name": "postmaster", "domainId": f"#dom-{env}", "enable": True}},
            "roles": {"@type": "User"},
        }
    entries.append(upsert("Account", ["name"], accounts))
    return entries


def main() -> None:
    zone, hostname, *pairs = sys.argv[1:]
    domains = dict(pair.split("=", 1) for pair in pairs)
    if not domains or any(not env or not domain for env, domain in domains.items()):
        raise SystemExit("usage: render-plan.py <zone> <hostname> <env>=<domain>...")
    passwords = json.loads(os.environ["MAIL_PASSWORDS"])
    missing = sorted(set(domains) - set(passwords))
    if missing:
        raise SystemExit(f"no mailbox password for {missing}")
    for entry in plan(zone.lower(), hostname.lower(), {k: v.lower() for k, v in domains.items()}, passwords):
        sys.stdout.write(json.dumps(entry, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
