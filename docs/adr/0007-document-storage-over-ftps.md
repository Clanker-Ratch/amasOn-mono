# 0007. Document storage over FTPS

- **Status:** Proposed
- **Date:** 2026-12-15
- **Issue:** #142

## Context

The course requires a file server using FTP. The API already controls folder
permissions and stores a UUID key for each document. Those rules apply when
the file bytes live on another server.

## Decision

Expose private disk and FTP implementations through one storage interface in
the document module. Select the backend with `DOCUMENT_STORAGE_BACKEND`.
Local disk remains the default. The FTP backend starts explicit TLS before
authenticating, protects data transfers and checks the server certificate
against the system trust store. Plain FTP requires `DOCUMENT_FTP_TLS=false`.

The application uses binary transfers and exposes downloads only through the
permission-checked API. Document deletion keeps the existing soft-delete
semantics. A failed metadata insert triggers cleanup of the newly uploaded
file. Existing files are left in their current backend until a separately
planned migration.

## Consequences

Deployed environments need an FTP service, passive data ports and credentials
configured outside Git. If the certificate identifies the public hostname and
the API connects over an internal hostname, set `DOCUMENT_FTP_TLS_NAME` to the
certificate hostname. The deployment and firewall changes belong to #143 and
its linked infrastructure work.
For a private CA, mount its public PEM bundle and set `DOCUMENT_FTP_CA_FILE`.
The API adds those roots to the system trust store and verifies the server name.

Uploads hold the folder lock while storing the file so permission changes and
folder updates cannot race the upload. The FTPS storage operation has a 15-second timeout.
