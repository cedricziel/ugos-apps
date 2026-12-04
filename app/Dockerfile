# Build context: repository root (the app depends on crates/catalog).
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY app app
RUN cargo build --release --locked -p ugos-catalog-app

# docker:cli ships the docker CLI with the compose plugin, which the app drives.
FROM docker:29-cli
COPY --from=build /src/target/release/ugos-catalog-app /usr/local/bin/ugos-catalog-app
ENV CATALOG_DATA_DIR=/data
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s \
  CMD wget -qO- http://127.0.0.1:8080/healthz >/dev/null || exit 1
ENTRYPOINT ["ugos-catalog-app"]
