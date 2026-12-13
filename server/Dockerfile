# syntax=docker/dockerfile:1

# Vela szerver – Linux-kép. A tároló gyökeréből épül (a motor is kell hozzá):
#   docker build -f server/Dockerfile -t vela-server .
# A deploy/compose.yaml ugyanígy építi.

FROM rust:1.100-trixie AS build
WORKDIR /src
# Az sqlx a lekérdezéseket a server/.sqlx alapján ellenőrzi, adatbázis nélkül.
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p vela-server \
    && cp target/release/vela-server /usr/local/bin/vela-server

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --user-group --home-dir /data --no-create-home vela \
    && mkdir /data \
    && chown vela:vela /data
COPY --from=build /usr/local/bin/vela-server /usr/local/bin/vela-server
USER vela
ENV VELA_LISTEN=0.0.0.0:8080 VELA_DATA_DIR=/data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["vela-server"]
