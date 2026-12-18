#!/usr/bin/env bash
# Pic de mémoire de rustc pendant une commande cargo (banc du découpage d'ent-db, voir
# conceptions/PLAN_DECOUPE_ENT_DB.md). Échantillonne le RSS cumulé de tous les processus `rustc` toutes les 2 s.
# Usage : scripts/decoupe-ent-db/mesure_pic_rustc.sh [paquet]   (défaut : ent-db)
# Réglages du banc : -j1, sans info de débogage, sans incrémental (comme la CI).
set -euo pipefail
paquet="${1:-ent-db}"
racine="$(cd "$(dirname "$0")/../.." && pwd)"
journal="$(mktemp)"
cd "$racine"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=1
cargo test --locked -p "$paquet" --features labo --lib --no-run >"$journal" 2>&1 &
pid=$!
pic=0
while kill -0 "$pid" 2>/dev/null; do
  r=$(ps -eo rss,comm | awk '$2=="rustc"{s+=$1} END{print s+0}')
  [ "$r" -gt "$pic" ] && pic=$r
  sleep 2
done
if wait "$pid"; then etat=ok; else etat="ÉCHEC (voir $journal)"; fi
echo "paquet=$paquet pic_rustc=$((pic / 1024)) Mo état=$etat"
