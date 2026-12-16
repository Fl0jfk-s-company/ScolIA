#!/usr/bin/env bash
# Lance une commande lourde (compilation d'ent-db/ent-api) dans un cgroup à mémoire plafonnée.
#
# Pourquoi : un runner gratuit a 15 Go. Quand rustc dépasse la mémoire ET l'échange, la machine entière se fige,
# l'agent du runner ne répond plus et GitHub écrit « runner perdu » (la file perd alors une heure). Dans un cgroup,
# seul le processus fautif est ralenti puis tué (code 137) : le runner survit, cargo échoue proprement et l'étape
# réessaie à -j1.
#
#   Pas de MemoryHigh : il ralentit le cgroup sans fin (essai du 16-12 : processus figé, jamais tué).
#   MemoryMax  : plafond dur de mémoire vive ; on laisse ~3 Go au système et à l agent du runner.
#   MemorySwapMax : l'échange que le cgroup peut utiliser.
#
# Usage : scripts/ci/plafond.sh commande [arguments…]   (variables PLAFOND_MAX / PLAFOND_ECHANGE)
set -euo pipefail
[ "$#" -gt 0 ] || { echo "usage: $0 commande [args…]" >&2; exit 2; }
if ! command -v systemd-run >/dev/null 2>&1 || ! sudo -n true 2>/dev/null; then
  echo "::warning::plafond mémoire indisponible (systemd-run ou sudo absent), commande lancée sans plafond"
  exec "$@"
fi
exec sudo -E env "PATH=$PATH" systemd-run --scope --quiet --collect \
  --uid="$(id -u)" --gid="$(id -g)" \
  -p "MemoryMax=${PLAFOND_MAX:-12G}" -p "MemorySwapMax=${PLAFOND_ECHANGE:-6G}" \
  -- "$@"
