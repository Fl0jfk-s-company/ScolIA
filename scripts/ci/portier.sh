#!/usr/bin/env bash
# Portier : vérifie EN LOCAL un paquet de PR empilées sur ENT, avant de les armer dans la file de versement.
#
# Pourquoi : la file (merge queue) ne révèle un rejet qu'après 1 h à 1 h 30. Les rejets observés viennent soit d'un
# défaut propre à une PR (migration invalide, test dépendant de la date, registre mal trié), soit d'une incompatibilité
# entre PR du même paquet (numéro de migration en double, registre qui se déclasse, compilation des tests). Le portier
# rejoue ces contrôles sur le paquet EMPILÉ, en ~15-40 min, sur une vraie base PostgreSQL locale.
#
# Il n'affaiblit, ne saute et ne filtre AUCUN test pour le faire passer : il joue un SOUS-ENSEMBLE ciblé de la suite,
# jamais une version assouplie. Il ne remplace pas la CI complète de la file (3 700+ tests, ~400 min de runner) : un
# « paquet sain » veut dire « les causes de rejet connues sont écartées », pas « la file passera à coup sûr ».
#
# Usage :
#   scripts/ci/portier.sh [options] PR [PR…]
#     --file            empile sur la pointe de la file (gh-readonly-queue/ENT/*) : ENT + PR déjà en file
#     --base REF        base explicite (défaut : origin/ENT)
#     --tout-labo       joue tous les tests des crates touchés (sinon : modules touchés + contrôles toujours joués)
#     --sans-tests      s'arrête après fusion, contrôles statiques et `cargo check --tests` (≈ 5-15 min)
#     --garder          ne supprime pas l'arbre de travail ni la base à la fin
# Variables : PORTIER_PG_EXTERNE (+ ENT_DATABASE_URL : utilise ce PostgreSQL au lieu d'en lancer un), PORTIER_DIR (défaut /tmp/portier), PORTIER_PG_PORT (5433), PORTIER_THREADS (1), GRAPPE_REPO.
# Sortie : code 0 = paquet sain ; 1 = PR fautive ou contrôle rouge (nommé) ; 2 = usage/environnement.
# Jamais : push, auto-merge, accès à une base distante. Tout est local et jetable.
set -euo pipefail

base="origin/ENT" file=0 tout=0 sans_tests=0 garder=0 prs=()
while [ $# -gt 0 ]; do
  case "$1" in
    --file) file=1 ;;
    --base) base="$2"; shift ;;
    --tout-labo) tout=1 ;;
    --sans-tests) sans_tests=1 ;;
    --garder) garder=1 ;;
    -h|--help) sed -n 2,26p "$0"; exit 0 ;;
    ''|*[!0-9]*) echo "argument inconnu : $1" >&2; exit 2 ;;
    *) prs+=("$1") ;;
  esac
  shift
done
[ "${#prs[@]}" -ge 1 ] || { echo "au moins un numéro de PR attendu (voir --help)" >&2; exit 2; }

depot="$(git rev-parse --show-toplevel)"
racine="${PORTIER_DIR:-/tmp/portier}"
port="${PORTIER_PG_PORT:-5433}"
threads="${PORTIER_THREADS:-1}"
horodatage="$(date -u +%Y%m%d-%H%M%S)"
tree="$racine/$horodatage"
pgdata="/dev/shm/portier-pg-$horodatage"
rouge=0
etape() { printf '\n== %s\n' "$*"; }
echec() { printf 'PORTIER ROUGE : %s\n' "$*" >&2; rouge=1; }

pg_bin="$(ls -d /usr/lib/postgresql/*/bin 2>/dev/null | sort -V | tail -1 || true)"
nettoyer() {
  [ -d "$pgdata" ] && { "$pg_bin/pg_ctl" -D "$pgdata" -m immediate stop >/dev/null 2>&1 || true; rm -rf "$pgdata"; }
  if [ "$garder" -eq 0 ]; then git -C "$depot" worktree remove --force "$tree" >/dev/null 2>&1 || true; fi
}
trap nettoyer EXIT

# --- 1. Base et empilement ---------------------------------------------------------------------------------------
etape "Base et empilement des PR : ${prs[*]}"
git -C "$depot" fetch -q origin ENT
if [ "$file" -eq 1 ]; then
  # La pointe la plus récente de la file contient ENT + toutes les PR déjà en file avant elle.
  pointe="$(git -C "$depot" ls-remote origin 'refs/heads/gh-readonly-queue/ENT/*' | awk '{print $1" "$2}' | tail -n 1 || true)"
  if [ -n "$pointe" ]; then
    git -C "$depot" fetch -q origin "${pointe#* }:refs/portier/pointe-file"
    base="refs/portier/pointe-file"
    echo "base = pointe de la file (${pointe#* })"
  else
    echo "file vide : base = origin/ENT"
  fi
fi
mkdir -p "$racine"
git -C "$depot" worktree add -q --detach "$tree" "$base"
cd "$tree"
for n in "${prs[@]}"; do
  git fetch -q origin "refs/pull/$n/head:refs/portier/pr-$n"
  if ! git merge --no-ff -q -m "Portier : PR #$n" "refs/portier/pr-$n"; then
    git merge --abort || true
    echo "PORTIER ROUGE : la PR #$n est en conflit avec la base ou une PR précédente du paquet : la sortir ou la rebaser." >&2
    exit 1
  fi
  echo "fusionnée : #$n"
done
fichiers="$(git diff --name-only "$base"...HEAD)"

# --- 2. Contrôles statiques (secondes) -------------------------------------------------------------------------------
etape "Contrôles statiques"
mig_dir="ent-rust/migrations"
nouvelles="$(git diff --name-only --diff-filter=A "$base"...HEAD -- "$mig_dir" | xargs -r -n1 basename | sort || true)"
if [ -n "$nouvelles" ]; then
  echo "migrations ajoutées par le paquet : $(echo "$nouvelles" | wc -l)"
  # Numéro déjà pris : par une autre nouvelle migration du paquet, ou par une migration de la base.
  doublons="$(ls "$mig_dir" | sed -E 's/^([0-9]+)_.*/\1/' | sort | uniq -d || true)"
  for d in $doublons; do
    if echo "$nouvelles" | grep -q "^${d}_"; then
      echec "numéro de migration $d en double : $(ls "$mig_dir" | grep "^${d}_" | tr '\n' ' ')"
    fi
  done
  # Une migration versée ne se renomme ni ne se retire (règle 38) : la compilation d'ent-db-noyau le contrôle aussi.
  supprimees="$(git diff --name-only --diff-filter=DR "$base"...HEAD -- "$mig_dir" || true)"
  [ -z "$supprimees" ] || echo "ATTENTION : migration retirée/renommée : $supprimees"
fi
if [ -f scripts/check-test-files-db-safety.mjs ] && command -v node >/dev/null; then
  node scripts/check-test-files-db-safety.mjs || echec "garde de sûreté des tests (accès à une base non locale)"
fi
[ "$rouge" -eq 0 ] || exit 1

# --- 3. Compilation des tests (le contrôle qui, en file, tombe après 1 h) ----------------------------------------------
cd ent-rust
# Cache de compilation PARTAGÉ entre passages (sinon chaque passage recompile tout, ent-db compris) et une seule
# compilation à la fois : ent-db demande 9 à 14 Go de pointe, deux rustc simultanés dépassent 15 Go (constaté : SIGKILL).
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$racine/target}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
# Moins de mémoire à la compilation (aucun effet sur les résultats des tests) : pas d'incrémental, pas de symboles de debug.
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
features="--features ent-api/labo,ent-lab/labo"
etape "cargo check --workspace --tests (même features que l'archive de la CI)"
lourd=("$depot/scripts/ci/plafond.sh")
{ [ -x "${lourd[0]}" ] && [ -d /run/systemd/system ] && sudo -n true 2>/dev/null; } || lourd=()   # plafond mémoire seulement si systemd+sudo
"${lourd[@]}" cargo check --locked --workspace --tests $features || { echec "compilation des tests"; exit 1; }
[ "$sans_tests" -eq 0 ] || { echo "paquet sain (compilation seulement)"; exit 0; }

# --- 4. PostgreSQL local jetable ----------------------------------------------------------------------------------------
etape "PostgreSQL local"
command -v cargo-nextest >/dev/null || { echo "cargo-nextest absent : cargo install cargo-nextest --locked --version 0.9.150" >&2; exit 2; }
if [ -n "${PORTIER_PG_EXTERNE:-}" ]; then
  # Job GitHub Actions : l'action postgres18 a déjà démarré le PostgreSQL de la CI (ENT_DATABASE_URL fourni).
  : "${ENT_DATABASE_URL:?PORTIER_PG_EXTERNE exige ENT_DATABASE_URL}"
  echo "PostgreSQL externe (celui de la CI)"
else
  [ -n "$pg_bin" ] || { echo "PostgreSQL absent (postgresql-server requis)" >&2; exit 2; }
  if [ "$(id -u)" -eq 0 ]; then echo "initdb refuse root : lancer le portier sous un utilisateur normal" >&2; exit 2; fi
  locale_pg="en_US.UTF-8"
  locale -a | grep -qi '^en_US.utf-\?8$' || { locale_pg="C.UTF-8"; echo "ATTENTION : locale en_US.UTF-8 absente, tri des textes différent de la CI (C.UTF-8)"; }
  "$pg_bin/initdb" -D "$pgdata" -A trust -U postgres --locale="$locale_pg" >/dev/null
  "$pg_bin/pg_ctl" -D "$pgdata" -o "-p $port -k /tmp -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c max_connections=300 -c listen_addresses=127.0.0.1" -l "$pgdata/log" -w start >/dev/null
  psql -h 127.0.0.1 -p "$port" -U postgres -v ON_ERROR_STOP=1 -qc "CREATE ROLE ent_ci SUPERUSER LOGIN" -c "CREATE DATABASE ent_ci_test OWNER ent_ci"
  export ENT_DATABASE_URL="postgres://ent_ci@127.0.0.1:$port/ent_ci_test"
fi
export ENT_ENV=test

# --- 5. Tests ciblés (aucun test n'est exclu ni assoupli) ---------------------------------------------------------------
etape "Sélection des tests"
# a) toujours : contrôles de migrations, de registre et de dates, les causes de rejet connues ;
filtre='test(/migr/) | test(/registre/) | test(/annee_scolaire|periode|calendrier/)'
# b) les modules et crates touchés par le paquet.
crates="$(echo "$fichiers" | sed -nE 's#^ent-rust/crates/([^/]+)/.*#\1#p' | sort -u)"
for c in $crates; do
  if [ "$tout" -eq 1 ] || [ "$c" != "ent-db" ]; then
    filtre="$filtre | package($c)"
  fi
done
if [ "$tout" -eq 0 ]; then
  for f in $(echo "$fichiers" | sed -nE 's#^ent-rust/crates/ent-db/src/([a-z0-9_]+)\.rs$#\1#p' | sort -u); do
    filtre="$filtre | test(/^$f::/)"
  done
fi
echo "crates touchés : $(echo $crates | tr '\n' ' ')"
echo "filtre nextest : $filtre"
etape "Compilation des binaires de test"
# Mémoire : dans le cgroup de plafond.sh, un rustc tué arrête TOUT le groupe (« Terminated ») ; comme la CI d'ENT,
# on réessaie alors à une seule compilation à la fois (ce qui est déjà compilé est gardé).
compiler=(cargo nextest run --no-run --locked --workspace $features)
"${lourd[@]}" "${compiler[@]}" || {
  echo "compilation interrompue (mémoire ?) : nouvel essai à -j1"
  CARGO_BUILD_JOBS=1 "${lourd[@]}" "${compiler[@]}" || { echec "compilation des binaires de test"; exit 1; }
}
etape "cargo nextest run (--test-threads $threads, --no-fail-fast)"
"${lourd[@]}" cargo nextest run --locked --workspace $features -E "$filtre" \
  --test-threads "$threads" --no-fail-fast --color never || { echec "tests ciblés rouges (journal ci-dessus)"; exit 1; }

echo
echo "PORTIER VERT : paquet ${prs[*]} sain sur ${base}. Causes de rejet connues écartées ; la file garde la suite complète."
