#!/usr/bin/env bash
# Lance une commande lourde (compilation d'ent-db/ent-api) dans un cgroup à mémoire plafonnée.
#
# Pourquoi : un runner gratuit a 15 Go. Quand rustc dépasse la mémoire ET l'échange, la machine entière se fige,
# l'agent du runner ne répond plus et GitHub écrit « runner perdu » (la file perd alors une heure). Dans un cgroup,
# seul le processus fautif est tué (code 137) : le runner survit, cargo échoue proprement et l'étape réessaie à -j1.
#
#   Pas de MemoryHigh : il ralentit le cgroup sans fin (essai du 16-12 : processus figé, jamais tué).
#   MemoryMax     : plafond dur de mémoire vive ; on laisse ~2,5 Go au système et à l'agent du runner.
#   MemorySwapMax : l'échange que le cgroup peut utiliser. Mesuré le 16-12 (sonde, clippy labo à froid) : deux
#                   clippy-driver simultanés demandent ~18 Go (RAM + échange) ; à 12 Go + 6 Go le noyau tuait
#                   rustc (OOM), à 13 Go + 12 Go on retrouve la marge qui passait avant le plafond.
#   CARGO_BUILD_JOBS : 2 par défaut (moins de rustc simultanés = pic plus bas), sauf si l'appelant le fixe (-j1).
#
# L'environnement est recopié à l'identique (sudo -E est ignoré sur les runners) : sinon cargo perdrait
# RUSTUP_TOOLCHAIN, CARGO_PROFILE_DEV_DEBUG, RUST_MIN_STACK… et recompilerait autrement.
#
# Usage : scripts/ci/plafond.sh commande [arguments…]   (variables PLAFOND_MAX / PLAFOND_ECHANGE)
set -euo pipefail
[ "$#" -gt 0 ] || { echo "usage: $0 commande [args…]" >&2; exit 2; }
if ! command -v systemd-run >/dev/null 2>&1 || ! sudo -n true 2>/dev/null; then
  echo "::warning::plafond mémoire indisponible (systemd-run ou sudo absent), commande lancée sans plafond"
  exec "$@"
fi
# systemd-run cherche l'exécutable avec le PATH de sudo (secure_path), pas le nôtre : chemin absolu obligatoire.
cmd="$(command -v -- "$1")" || { echo "plafond.sh : commande introuvable : $1" >&2; exit 127; }
shift
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
reglages=()
while IFS= read -r -d '' kv; do
  case "$kv" in
    BASH_FUNC_*|_=*|SUDO_*|OLDPWD=*|SHLVL=*) ;;
    *) reglages+=("--setenv=$kv") ;;
  esac
done < <(env -0)
# OOMPolicy=continue : par défaut systemd arrête tout le groupe (SIGTERM, code 143) dès qu'un processus manque de
# mémoire ; ainsi seul rustc est tué, cargo dit lequel, et le noyau est interrogé ci-dessous.
rc=0
sudo systemd-run --scope --quiet --collect \
  --uid="$(id -u)" --gid="$(id -g)" --working-directory="$PWD" \
  -p "MemoryMax=${PLAFOND_MAX:-13G}" -p "MemorySwapMax=${PLAFOND_ECHANGE:-24G}" -p OOMPolicy=continue \
  "${reglages[@]}" \
  -- "$cmd" "$@" || rc=$?
if [ "$rc" -ne 0 ]; then
  echo "plafond.sh : échec (code $rc), état de la mémoire :"
  free -h || true
  sudo dmesg 2>/dev/null | grep -iE "out of memory|oom-kill|killed process" | tail -5 || true
fi
exit "$rc"
