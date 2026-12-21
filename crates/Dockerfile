# Builds one binary of the Cargo workspace (api or simulator) into a small
# image with no compiler. Build context: the repository root.
#   docker build -f crates/Dockerfile --build-arg BINARY=api .
# Images are built on ARM runners for the Oracle A1 VMs, so no cross-compiling.

FROM rust:1-bookworm AS build
ARG BINARY
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p "$BINARY" \
    && cp "target/release/$BINARY" /app \
    # Owned by the distroless "nonroot" user, so a named volume mounted here
    # starts writable for the API's documents.
    && mkdir -p /data/documents && chown -R 65532:65532 /data

# cc: glibc and libgcc, which Rust binaries link against; includes CA
# certificates for the TLS connection to MariaDB.
FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
COPY --from=build /app /app
COPY --from=build --chown=65532:65532 /data /var/lib/amason
ENTRYPOINT ["/app"]

FROM runtime AS auth-service
ENTRYPOINT ["/app", "--auth-service"]

# The documents' FTPS server (#548, ADR 0012), from the same API binary.
FROM runtime AS ftp-service
ENTRYPOINT ["/app", "--ftp-service"]

FROM runtime AS default
