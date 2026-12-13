# syntax=docker/dockerfile:1

# Vela szerver – Linux-kép, benne a webes admin felülettel. A tároló gyökeréből épül (a motor
# és a design tokenek is kellenek hozzá):
#   docker build -f server/Dockerfile -t vela-server .
# A deploy/compose.yaml ugyanígy építi.

# A webes admin felület (admin-web/dist).
FROM node:24-trixie-slim AS web
WORKDIR /src/admin-web
COPY admin-web/package.json admin-web/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY design/tokens/build/ /src/design/tokens/build/
COPY design/arculat/02-ikonok/web-admin/ /src/design/arculat/02-ikonok/web-admin/
COPY admin-web/ ./
RUN npm run build

FROM rust:1.100-trixie AS build
WORKDIR /src
# Az sqlx a lekérdezéseket a server/.sqlx alapján ellenőrzi, adatbázis nélkül.
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
# Csak a Rust-munkaterület: a felület változása így nem fordítja újra a szervert.
COPY Cargo.toml Cargo.lock ./
COPY engine/ engine/
COPY packages/vela_engine/rust/ packages/vela_engine/rust/
# A munkaterület tagja (a Windows-telepítő); a szerverhez nem fordul, de a cargo-nak kell.
COPY installer/ installer/
COPY server/ server/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p vela-server \
    && cp target/release/vela-server /usr/local/bin/vela-server

FROM debian:trixie-slim
# Az ffmpeg az átkódoláshoz kell (mobilnet: FLAC 16 bit, Opus); a Debian csomagja soxr-rel és
# libopusszal fordul. A szerver külön folyamatként indítja.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata ffmpeg \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --user-group --home-dir /data --no-create-home vela \
    && mkdir /data \
    && chown vela:vela /data
COPY --from=build /usr/local/bin/vela-server /usr/local/bin/vela-server
COPY --from=web /src/admin-web/dist /app/web
USER vela
ENV VELA_LISTEN=0.0.0.0:8080 VELA_DATA_DIR=/data VELA_WEB_DIR=/app/web
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["vela-server"]
