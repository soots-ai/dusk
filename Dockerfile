# The Dusk image: the Dusk server, PostgreSQL and the Rauthy identity provider. See docs/image.md.
FROM ghcr.io/sebadob/rauthy:0.38.5@sha256:21d2ecaa95c5dc47f40182d427ae3c3fb8645e0241cbf9833f904e5cd529f423 AS rauthy

FROM rust:1.101.0-trixie AS build
WORKDIR /src
# What the build of the web client needs. See docs/build.md.
RUN rustup target add wasm32-unknown-unknown \
    && cargo install --locked wasm-bindgen-cli --version 0.2.131
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# vendor/ is not in git: fill it with the locked dependencies, then compile offline from it.
RUN mkdir .cargo && cargo vendor --locked vendor > .cargo/config.toml
RUN cargo build --release --offline --locked --package dusk

FROM postgres:17.12-trixie
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /src/target/release/dusk /usr/local/bin/dusk
COPY --from=rauthy /app/rauthy /usr/local/bin/rauthy
COPY image/rauthy.toml /etc/dusk/rauthy.toml
COPY image/start.sh /usr/local/bin/dusk-start
RUN chmod 644 /etc/dusk/rauthy.toml \
    && chmod 755 /usr/local/bin/dusk-start \
    && install -d -o postgres -g postgres -m 0700 /var/lib/rauthy
# The base image already declares /var/lib/postgresql/data as a volume.
VOLUME /var/lib/rauthy
# The base image's postgres user.
USER 999:999
EXPOSE 8080
STOPSIGNAL SIGTERM
ENTRYPOINT ["dusk-start"]
