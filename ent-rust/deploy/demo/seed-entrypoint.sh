#!/usr/bin/env bash
# Point d'entrée de l'image « seed » : une sous-commande par étape de l'installation de démo.
#   generer [--jour AAAA-MM-JJ]   régénère donnees/ pour ce jour, puis contrôle (94 contrôles)
#   verifier                      contrôle hors ligne du jeu (seed_demo --verifier), aucune base
#   charger                       charge le jeu en base (seed_demo --charger) ; rejouable
#   roles                         vérifie que chaque rôle se connecte (via le proxy publié)
#   aide
# Le dossier /demo contient generateur/ et donnees/ (monté par le compose).
set -euo pipefail

DEMO=/demo
cmd="${1:-aide}"
[ "$#" -gt 0 ] && shift

cible_non_prod() {
  case "${ENT_ENV:-}${SCOLA_ENV:-}" in
    *[Pp][Rr][Oo][Dd]*) echo "refus : environnement de production" >&2; exit 3 ;;
  esac
}

case "$cmd" in
  generer)
    jour=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --jour) jour="${2:?--jour attend AAAA-MM-JJ}"; shift 2 ;;
        *) echo "option inconnue : $1" >&2; exit 64 ;;
      esac
    done
    [ -f "$DEMO/generateur/generer_demo.py" ] || { echo "introuvable : $DEMO/generateur/generer_demo.py (monter le dossier demo)" >&2; exit 2; }
    args=(--sortie "$DEMO/donnees")
    [ -n "$jour" ] && args+=(--jour "$jour")
    python3 "$DEMO/generateur/generer_demo.py" "${args[@]}"
    python3 "$DEMO/generateur/verifier_demo.py" "$DEMO/donnees"
    ;;
  verifier)
    exec seed_demo --verifier "$DEMO/donnees"
    ;;
  charger)
    cible_non_prod
    : "${ENT_DATABASE_URL:?ENT_DATABASE_URL requis}"
    seed_demo --verifier "$DEMO/donnees"
    exec seed_demo --charger "$DEMO/donnees" --base "$ENT_DATABASE_URL"
    ;;
  roles)
    exec python3 -I /usr/local/bin/verifier_roles.py --demo-dir "$DEMO" --base "${DEMO_URL:-http://127.0.0.1:8080}" "$@"
    ;;
  aide|-h|--help)
    sed -n '2,8p' "$0"
    ;;
  *)
    echo "sous-commande inconnue : $cmd (voir aide)" >&2
    exit 64
    ;;
esac
