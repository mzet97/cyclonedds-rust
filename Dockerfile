# Stage 1: Build cyclonedds-rust CLI with all dependencies
FROM rust:1.85-bookworm AS builder

RUN apt-get update && apt-get install -y \
    cmake \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /usr/src/cyclonedds-rust

# Cache dependencies by copying manifests first
COPY Cargo.toml Cargo.lock ./
COPY cyclonedds-src/Cargo.toml cyclonedds-src/
COPY cyclonedds-rust-sys/Cargo.toml cyclonedds-rust-sys/
COPY cyclonedds-derive/Cargo.toml cyclonedds-derive/
COPY cyclonedds-build/Cargo.toml cyclonedds-build/
COPY cyclonedds-idlc/Cargo.toml cyclonedds-idlc/
COPY cyclonedds-cli/Cargo.toml cyclonedds-cli/
COPY cyclonedds-bench/Cargo.toml cyclonedds-bench/
COPY cyclonedds-test-suite/Cargo.toml cyclonedds-test-suite/
COPY cyclonedds/Cargo.toml cyclonedds/
COPY cargo-cyclonedds/Cargo.toml cargo-cyclonedds/

# Create dummy lib.rs files so cargo can resolve the workspace
RUN mkdir -p cyclonedds-src/src && echo "" > cyclonedds-src/src/lib.rs \
    && mkdir -p cyclonedds-rust-sys/src && echo "" > cyclonedds-rust-sys/src/lib.rs \
    && mkdir -p cyclonedds-derive/src && echo "" > cyclonedds-derive/src/lib.rs \
    && mkdir -p cyclonedds-build/src && echo "" > cyclonedds-build/src/lib.rs \
    && mkdir -p cyclonedds-idlc/src && echo "" > cyclonedds-idlc/src/lib.rs \
    && mkdir -p cyclonedds-bench/src && echo "" > cyclonedds-bench/src/lib.rs \
    && mkdir -p cyclonedds-test-suite/src && echo "" > cyclonedds-test-suite/src/lib.rs \
    && mkdir -p cyclonedds/src && echo "" > cyclonedds/src/lib.rs \
    && mkdir -p cargo-cyclonedds/src && echo "" > cargo-cyclonedds/src/lib.rs \
    && mkdir -p cyclonedds-cli/src && echo "fn main() {}" > cyclonedds-cli/src/main.rs

RUN cargo build --release --bin cyclonedds-cli -p cyclonedds-cli || true

# Copy full source and build for real
COPY . .
RUN cargo build --release --bin cyclonedds-cli -p cyclonedds-cli

# Stage 2: Minimal runtime image
#
# `debian:bookworm-slim`, not distroless. The distroless base was chosen to stop
# shipping Perl, gzip and bsdutils, and that reasoning still holds -- but it lags
# Debian's security updates, and two HIGH CVEs with a fix available
# (CVE-2026-136270 in libc6, CVE-2026-84782 in libssl3) stayed unpatched in
# `gcr.io/distroless/cc-debian12:nonroot` across six consecutive releases,
# failing the Trivy gate every time. Nothing in this repo can patch a base image
# that has not shipped the fix, so the runtime image goes back to a base that can
# be upgraded.
#
# Still minimal on purpose: no Perl, no gzip, no bsdutils -- the packages that
# made the earlier debian-slim image a CVE treadmill are not installed.
# `apt-get upgrade` runs at build time and picks up the security updates the
# distroless base was missing; `apt-get install` adds only what a Rust gnu-target
# binary needs at run time (libgcc-s1, libstdc++6) plus ca-certificates.
#
# HEALTHCHECK stays in exec form: it works with or without a shell.
FROM debian:bookworm-slim

ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
    && apt-get upgrade -y --with-new-pkgs \
    && apt-get install -y --no-install-recommends ca-certificates libgcc-s1 libstdc++6 \
    && mkdir -p /home/nonroot && chown 65532:65532 /home/nonroot \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /usr/src/cyclonedds-rust/target/release/cyclonedds-cli /usr/local/bin/cyclonedds-cli

# Same uid/gid the distroless `nonroot` user had; a numeric USER needs no passwd
# entry.
USER 65532:65532
WORKDIR /home/nonroot

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD ["cyclonedds-cli", "health", "__healthcheck"]

ENTRYPOINT ["cyclonedds-cli"]
CMD ["--help"]
