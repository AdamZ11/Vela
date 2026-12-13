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

# Saját, csak LGPL-es ffmpeg és ffprobe (tools/ffmpeg): csak az, ami a Velának kell (átkódolás,
# videók adatai, borítókép, hangkivonat, hangszint-elemzés). A külső könyvtárak (soxr, opus,
# dav1d, zimg) a Debian csomagjai, a futtatáshoz csak a .so-k kellenek a képbe.
# A tesztekhez: --target ffmpeg --build-arg FFMPEG_TESZT=1 (szintetikus források, mpeg4 kódoló).
FROM debian:trixie-slim AS ffmpeg
RUN --mount=type=cache,target=/var/cache/apt,sharing=locked \
    --mount=type=cache,target=/var/lib/apt,sharing=locked \
    rm -f /etc/apt/apt.conf.d/docker-clean \
    && apt-get update \
    && apt-get install -y --no-install-recommends build-essential nasm pkg-config curl ca-certificates \
       xz-utils libsoxr-dev libopus-dev libdav1d-dev libzimg-dev zlib1g-dev
# A forrás letöltése és ellenőrzése (rögzített verzió és SHA-256) külön réteg: a kapcsolók
# változása nem tölti le újra.
COPY tools/ffmpeg/forrasok.env tools/ffmpeg/letolt.sh /src/tools/ffmpeg/
RUN . /src/tools/ffmpeg/forrasok.env \
    && sh /src/tools/ffmpeg/letolt.sh "$FFMPEG_URL" "$FFMPEG_SHA256" /tmp/ffmpeg.tar.xz \
    && mkdir /src/ffmpeg \
    && tar -xJf /tmp/ffmpeg.tar.xz -C /src/ffmpeg --strip-components=1 \
    && rm /tmp/ffmpeg.tar.xz
COPY tools/ffmpeg/ /src/tools/ffmpeg/
ARG FFMPEG_TESZT=
RUN FFMPEG_TESZT=$FFMPEG_TESZT sh /src/tools/ffmpeg/build-ffmpeg.sh /src/ffmpeg /opt/ffmpeg --enable-pthreads \
    && strip /opt/ffmpeg/bin/ffmpeg /opt/ffmpeg/bin/ffprobe \
    && doc=/opt/ffmpeg/share/doc/vela-ffmpeg && mkdir -p "$doc" \
    && cp /src/tools/ffmpeg/LICENSE-ffmpeg.txt /src/tools/ffmpeg/configure-flags.txt /src/tools/ffmpeg/forrasok.env "$doc"/ \
    && cp /src/ffmpeg/COPYING.LGPLv2.1 "$doc"/ \
    && /opt/ffmpeg/bin/ffmpeg -hide_banner -buildconf > "$doc"/buildconf.txt

FROM debian:trixie-slim
# Az ffmpeg a saját buildünk (lásd fent); a szerver külön folyamatként indítja. A képbe csak a
# futtatáshoz kellő könyvtárak kerülnek (soxr, opus, dav1d, zimg).
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata libsoxr0 libopus0 libdav1d7 libzimg2 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --user-group --home-dir /data --no-create-home vela \
    && mkdir /data \
    && chown vela:vela /data
COPY --from=ffmpeg /opt/ffmpeg/bin/ffmpeg /opt/ffmpeg/bin/ffprobe /usr/local/bin/
# Az LGPL-hez: licenc, a forrás helye és a build kapcsolói.
COPY --from=ffmpeg /opt/ffmpeg/share/doc/vela-ffmpeg/ /usr/local/share/doc/vela-ffmpeg/
COPY --from=build /usr/local/bin/vela-server /usr/local/bin/vela-server
COPY --from=web /src/admin-web/dist /app/web
USER vela
ENV VELA_LISTEN=0.0.0.0:8080 VELA_DATA_DIR=/data VELA_WEB_DIR=/app/web
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["vela-server"]
