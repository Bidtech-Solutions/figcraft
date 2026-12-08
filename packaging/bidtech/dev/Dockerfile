# A Linux toolchain for building and testing FigCraft from a computer without Rust (the Bidtech
# work laptop runs Windows with Docker Desktop only). Used by dev/cargo.sh and dev/build-images.sh.
FROM rust:1-bookworm

RUN rustup component add clippy rustfmt \
 && rustup target add wasm32-unknown-unknown

# trunk, the same version as the upstream release workflow, checked against its published SHA-256.
ARG TRUNK_VERSION=0.21.14
RUN set -eux; \
    url="https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz"; \
    curl --proto '=https' -fsSL -o /tmp/trunk.tar.gz "$url"; \
    curl --proto '=https' -fsSL -o /tmp/trunk.sha256 "$url.sha256"; \
    echo "$(awk '{print $1}' /tmp/trunk.sha256)  /tmp/trunk.tar.gz" | sha256sum -c -; \
    tar -xz -C /usr/local/cargo/bin -f /tmp/trunk.tar.gz trunk; \
    rm /tmp/trunk.tar.gz /tmp/trunk.sha256; \
    trunk --version

RUN apt-get update \
 && apt-get install -y --no-install-recommends zip \
 && rm -rf /var/lib/apt/lists/*

ENV CARGO_TARGET_DIR=/target
WORKDIR /src
