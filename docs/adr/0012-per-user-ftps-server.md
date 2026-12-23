# 0012. Per-user FTPS server for the documents

- **Status:** Proposed
- **Date:** 2026-12-21
- **Issue:** #548

## Context

The evaluation asks for an FTP server where each user logs in with their own
account (FileZilla, curl) and the server, not only the web, enforces read,
write and owner permissions, writing every operation and refusal to the log.
Until now vsftpd had one shared account that only the API used
([ADR 0008](0008-document-storage-over-ftps.md)): it knew nothing about
users, folders or grants, which live in the database. Files are stored flat
by UUID, and their names, folders and permissions are rows.

## Decision

Serve the documents with an FTPS server written in Rust on
[libunftp](https://crates.io/crates/libunftp) 0.27 (Apache-2.0), with its
`ring` feature like the rest of the workspace. It is a mode of the API binary,
`api --ftp-service`, the way the authentication service is (`--auth-service`):

- **Login** with the app's user and password, through the same
  `authenticate_employee` as `POST /auth/login` (user name or email, lock after
  five failures). Anonymous logins are refused.
- **Tree** built from the database by `documents::ftp`, with the same
  functions the documents API uses: folder levels, grants, document
  visibility, trash and audit log. A file uploaded by FTP is a document row
  with its bytes in the same storage, so it appears in the web, and the other
  way round.
- **Levels.** View lists and downloads. Edit also uploads and creates
  folders, and renames or deletes only what the user owns. Owner (the owner of
  a private drive, the administrator in a shared drive, and the `owner` grant
  of #550) renames and deletes anything. Every refusal is a 550 and a `denied`
  entry.
- **TLS.** Explicit FTPS is required on the control and data connections
  whenever a certificate is configured (`FTP_TLS_CERT`, `FTP_TLS_KEY`).

## Alternatives considered

- **vsftpd or ProFTPD with virtual users from MariaDB**: they can check the
  password, but not the folder grants, the visibility of each document or the
  audit log, and they would show the UUID names instead of the documents.
- **A separate `ftp-service` crate**: it would need the document rules moved
  out of the API, a large refactor; a mode of the same binary reuses them as
  they are, with one image.
- **SFTP**: out of scope (#548); FileZilla and curl speak FTPS.

## Consequences

- The FTP server and the API read and write the same file storage (a shared
  volume in the deployment), so the API no longer needs FTP to store files.
  ADR 0008's FTP backend stays available but the deployment no longer uses
  it: #549 replaced vsftpd with this server.
- libunftp needs rustls 0.23.49, which deprecates the ring provider: the two
  places that build a rustls client configuration allow that deprecation until
  the workspace moves to another provider.
- Resumed uploads (`REST` before `STOR`) are refused: a file is stored whole,
  at most 10 MiB, as in the web.
