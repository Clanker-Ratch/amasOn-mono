#!/usr/bin/env python3
"""Writes the plan of the mail server for `stalwart-cli apply` (NDJSON).

Usage: render-plan.py <zone> <hostname> <env>=<domain>... > plan.ndjson

- <zone> is the Cloudflare zone that holds every mail domain (amas0n.me).
- <hostname> is the server's host name (mail.amas0n.me): MX, banner and the
  name its certificate covers. It must belong to one of the mail domains.
- Each <env>=<domain> is the public mail domain of an environment
  (prod=amas0n.me dev=dev.amas0n.me). dev and prod share the database, so
  each has its own domain. Each employee has a mailbox there, which the API of
  that environment creates with the environment's own account.

The mailbox passwords come as JSON in MAIL_PASSWORDS ({"prod": "...", ...}),
and the secrets of each environment's allowlist check (#552) in
MAIL_HOOK_SECRETS, never as arguments (those show up in the process list). Other secrets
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


def listeners() -> dict:
    """SMTP in, submission (465 with TLS, 587 with STARTTLS, where the API
    sends), IMAP with TLS, and HTTPS for the API, which creates the employees'
    mailboxes there. 8080 is plain HTTP inside the container, never published."""
    ports = [
        ("smtp", "smtp", 25, False),
        ("submissions", "smtp", 465, True),
        ("submission", "smtp", 587, False),
        ("imaps", "imap", 993, True),
        ("https", "http", 443, True),
        ("http", "http", 8080, False),
    ]
    return {
        name: {"name": name, "protocol": protocol, "bind": {f"[::]:{port}": True}, "implicitTls": tls}
        for name, protocol, port, tls in ports
    }


def hooks(host_env: str, domains: dict, secrets: dict) -> dict:
    """The allowlist check (#552): before accepting each recipient, the server
    asks the API of the environment whose domain sends or receives it. The API
    of the hosting VM is on the same Compose network; any other is reached at
    its own domain. If the API does not answer, the sender gets a temporary
    error and retries, so nothing passes unchecked and nothing is lost.
    postmaster gets DMARC and TLS reports from anyone, so it is not asked."""
    values = {}
    for env, domain in sorted(domains.items()):
        url = "http://api:3000" if env == host_env else f"https://{domain}"
        values[f"hook-{env}"] = {
            "url": f"{url}/api/v1/internal/mail-hook",
            "enable": {"match": {"0": {
                "if": f"(rcpt_domain == '{domain}' && rcpt != 'postmaster@{domain}') || sender_domain == '{domain}'",
                "then": "true",
            }}, "else": "false"},
            "stages": {"rcpt": True},
            "timeout": 10_000,
            "tempFailOnError": True,
            "maxResponseSize": 10_240,
            "allowInvalidCerts": False,
            "httpAuth": {
                "@type": "Basic",
                "username": "stalwart",
                "secret": {"@type": "Value", "secret": secrets[env]},
            },
        }
    return values


def plan(zone: str, hostname: str, domains: dict, passwords: dict, hook_secrets: dict) -> list:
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
            # Every employee has a mailbox of their own, which the API creates:
            # mail to any other address is refused, not kept for nobody.
            "catchAllAddress": None,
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
        # Every listener the server needs, declared here: Stalwart only adds
        # its default ones when it starts normally with none, and the first
        # start applies this plan in recovery mode, so a plan with only 587
        # would leave the server with nothing else (checked with 1.3.1).
        upsert("NetworkListener", ["name"], listeners()),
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
            # The API creates each employee's mailbox with this account and
            # gives it the employee's login password hash (#551). It can create,
            # find, read and update accounts and nothing more: the server
            # refuses to let it grant roles or permissions (Stalwart 1.3.1).
            "permissions": {"@type": "Merge", "enabledPermissions": {
                "sysAccountCreate": True, "sysAccountQuery": True, "sysAccountGet": True,
                "sysAccountUpdate": True, "sysDomainQuery": True, "sysDomainGet": True,
            }},
        }
    entries.append(upsert("Account", ["name"], accounts))
    entries.append(upsert("MtaHook", ["url"], hooks(host_env, domains, hook_secrets)))
    return entries


def main() -> None:
    zone, hostname, *pairs = sys.argv[1:]
    domains = dict(pair.split("=", 1) for pair in pairs)
    if not domains or any(not env or not domain for env, domain in domains.items()):
        raise SystemExit("usage: render-plan.py <zone> <hostname> <env>=<domain>...")
    passwords = json.loads(os.environ["MAIL_PASSWORDS"])
    hook_secrets = json.loads(os.environ["MAIL_HOOK_SECRETS"])
    for name, values in (("mailbox password", passwords), ("hook secret", hook_secrets)):
        missing = sorted(set(domains) - set(values))
        if missing:
            raise SystemExit(f"no {name} for {missing}")
    domains = {k: v.lower() for k, v in domains.items()}
    for entry in plan(zone.lower(), hostname.lower(), domains, passwords, hook_secrets):
        sys.stdout.write(json.dumps(entry, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
