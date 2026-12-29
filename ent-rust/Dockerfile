# syntax=docker/dockerfile:1
# Image de production du noyau ENT (`ent-api`).
# Build multi-étages : Rust (musl-free, rustls partout) → Debian slim.
#
#   docker build -t ent-api:local ent-rust
#   docker run --rm -p 8088:8088 \
#     -e ENT_DATABASE_URL='postgres://scola:***@db:5432/scola' \
#     ent-api:local
#
# Migrations : embarquées dans le binaire (`include_str!`) — appliquées au
# démarrage. L'inscription libre (/auth/register) et le labo sont ABSENTS des builds sans feature `labo` (L4) ; le binaire de production n'en contient pas le code (voir plus bas).

FROM rust:1.99-slim-bookworm AS builder
WORKDIR /app
# SHA git injecté dans le binaire (visible via GET /health) :
#   docker build --build-arg GIT_SHA="$(git rev-parse HEAD)" …
ARG GIT_SHA=dev
# `rust:slim` fournit gcc + libc pour les crates à composants natifs (ring).
# aws-lc-sys (TLS post-quantique, crate ent-tls) se compile avec cmake ; OpenSSL embarqué (`vendored`) avec perl et make.
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake perl make \
    && rm -rf /var/lib/apt/lists/*
COPY . .
# Production : SANS la feature `labo` (L4) — ni /labo/bootstrap, ni /auth/register
# libre, ni mot de passe public dans le binaire. Ne JAMAIS ajouter `--features labo` ici.
RUN GIT_SHA="$GIT_SHA" cargo build --release -p ent-api \
    && for motif in 'DevLocalPass1!' '/labo/bootstrap' '/auth/register' 'seed_labo_cast' '/mobile/labo' 'SERVICE_ENREGISTREMENT_SIMULE'; do \
         if grep -aqF -- "$motif" target/release/ent-api; then \
           echo "ERREUR : le binaire de production contient du code de labo ($motif)" >&2; exit 1; \
         fi; \
       done

# Lecteur de scans (socle 48, CG21) : programme à part, avec ses modèles et ONNX Runtime. Sources figées et vérifiées par
# empreinte (ocr/scripts) ; rien n'est téléchargé à l'exécution.
FROM rust:1.99-slim-bookworm AS lecteur
RUN apt-get update \
    && apt-get install -y --no-install-recommends python3 ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /ocr
COPY ocr .
RUN cargo build --release --locked \
    && install -D target/release/ent-ocr /opt/ent-ocr/ent-ocr \
    && python3 -I scripts/modeles.py /opt/ent-ocr/modeles \
    && python3 -I scripts/onnxruntime.py /opt/ent-ocr

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin ent
WORKDIR /app
# Le binaire sert les statiques via un chemin absolu figé à la compilation
# (`concat!(env!("CARGO_MANIFEST_DIR"), "/static")`) : on copie donc au même
# emplacement `/app/crates/ent-api/static`.
COPY --from=builder /app/target/release/ent-api /usr/local/bin/ent-api
COPY --from=builder /app/crates/ent-api/static /app/crates/ent-api/static
COPY --from=lecteur /opt/ent-ocr /opt/ent-ocr

ENV ENT_API_BIND=0.0.0.0:8088 \
    ENT_OCR_COMMANDE=/opt/ent-ocr/ent-ocr \
    ENT_OCR_MODELES=/opt/ent-ocr/modeles \
    ORT_DYLIB_PATH=/opt/ent-ocr/libonnxruntime.so \
    ENT_ENV=prod \
    RUST_LOG=info
USER ent
EXPOSE 8088

HEALTHCHECK --interval=30s --timeout=3s --start-period=30s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8088/health || exit 1

ENTRYPOINT ["/usr/local/bin/ent-api"]
