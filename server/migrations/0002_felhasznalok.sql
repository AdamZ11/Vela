-- Felhasználók és bejelentkezett eszközök (munkamenetek).

CREATE TABLE users (
    id                    bigserial PRIMARY KEY,
    username              text NOT NULL,
    -- kisbetűs alak: a bejelentkezés kis- és nagybetű-független
    username_key          text NOT NULL UNIQUE,
    display_name          text,
    role                  text NOT NULL CHECK (role IN ('admin', 'listener')),
    -- Argon2id, PHC formában
    password_hash         text NOT NULL,
    -- ideiglenes jelszó: az első belépéskor le kell cserélni
    must_change_password  boolean NOT NULL DEFAULT false,
    disabled              boolean NOT NULL DEFAULT false,
    created_at            timestamptz NOT NULL DEFAULT now(),
    updated_at            timestamptz NOT NULL DEFAULT now(),
    last_login_at         timestamptz
);

CREATE TABLE sessions (
    id            bigserial PRIMARY KEY,
    user_id       bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- a token BLAKE3-hash-e; maga a token csak az eszközön van meg
    token_hash    bytea NOT NULL UNIQUE,
    -- app: Bearer token; web: HttpOnly süti
    kind          text NOT NULL CHECK (kind IN ('app', 'web')),
    device_name   text NOT NULL,
    -- a kliens leírása (User-Agent)
    client        text,
    created_at    timestamptz NOT NULL DEFAULT now(),
    last_seen_at  timestamptz NOT NULL DEFAULT now(),
    last_ip       text
);
CREATE INDEX sessions_user ON sessions (user_id);
