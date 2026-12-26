#!/usr/bin/env bash
# Installation de démonstration ScolIA : un seul script, de zéro à « chaque rôle se connecte ».
#
#   ./demo.sh                        installe (équivaut à « installer »)
#   ./demo.sh installer [options]    images → base → données du jour → chargement → serveur → vérification des rôles
#   ./demo.sh roles                  revérifie que chaque rôle se connecte
#   ./demo.sh charger                rejoue le chargement des données (rejouable)
#   ./demo.sh etat | logs [service] | arreter
#   ./demo.sh reinit --oui           supprime la base et les fichiers de la démo (volumes)
#   ./demo.sh smoke                  démarre SANS données et vérifie que la pile répond (utilisé par la CI)
#
# Options de « installer » :
#   --jour AAAA-MM-JJ     jour de la démo pour la génération des données (défaut : aujourd'hui, ou le prochain
#                         jour ouvré si c'est un week-end : le moteur ne génère pas de séance dans le passé)
#   --propre              repart d'une base vierge ; la base n'est supprimée qu'après le téléchargement des images
#                         et la génération des données. Le jour de la démo, figer la version avec --tag sha-…
#   --demo-dir DOSSIER    dossier contenant generateur/ (donnees/ y est généré ; défaut : ./demo à la racine du dépôt,
#                         sinon /mnt/project-files/demo)
#   --tag ETIQUETTE       version des images : ENT (dernier build de la branche, défaut) ou sha-<12 premiers car.>
#   --sans-generer        n'appelle pas le générateur : charge donnees/ tel quel
#
# Réglages (variables d'environnement ou fichier .env) : DEMO_PORT (8080), DEMO_BIND (127.0.0.1), DEMO_PUBLIC_URL
# (http://localhost:<port>), DEMO_REGISTRY (ghcr.io/fl0jfk-s-company), DEMO_TAG (ENT).
# Prérequis sur la machine : Docker avec le plugin compose v2. Rien d'autre (Python et Rust sont dans les images).
set -euo pipefail

ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RACINE="$(cd "$ICI/../../.." && pwd)"
cd "$ICI"

info() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
echec() { printf '\033[31mERREUR : %s\033[0m\n' "$*" >&2; exit 1; }
compose() { docker compose --profile outils "$@"; }

# --- prérequis ---------------------------------------------------------------------------------------------
verifier_prerequis() {
  command -v docker >/dev/null 2>&1 || echec "docker est introuvable (installer Docker Engine ou Docker Desktop)"
  docker compose version >/dev/null 2>&1 || echec "le plugin « docker compose » (v2) est introuvable"
  docker info >/dev/null 2>&1 || echec "le démon Docker ne répond pas (est-il démarré ? droits sur le socket ?)"
}

# --- réglages ----------------------------------------------------------------------------------------------
creer_env() {
  if [ -f .env ]; then return 0; fi
  local mdp
  mdp="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
  umask 077
  cat > .env <<ENV
# Généré par demo.sh le $(date +%F). Ne pas verser. Mot de passe de la base de démo (joignable seulement en interne).
DEMO_DB_PASSWORD=$mdp
ENV
  echo "fichier .env créé"
}

charger_reglages() {
  creer_env
  # Les variables déjà posées dans l'environnement priment sur .env.
  local cle val
  while IFS='=' read -r cle val; do
    case "$cle" in ''|'#'*) continue ;; esac
    if [ -z "${!cle+x}" ]; then export "$cle=$val"; fi
  done < .env
  export DEMO_PORT="${DEMO_PORT:-8080}"
  export DEMO_BIND="${DEMO_BIND:-127.0.0.1}"
  export DEMO_PUBLIC_URL="${DEMO_PUBLIC_URL:-http://localhost:$DEMO_PORT}"
  export DEMO_REGISTRY="${DEMO_REGISTRY:-ghcr.io/fl0jfk-s-company}"
  export DEMO_TAG="${DEMO_TAG:-ENT}"
  local hote="${DEMO_PUBLIC_URL#*://}"; hote="${hote%%/*}"; hote="${hote%%:*}"
  # Origines acceptées par le relais de session (CSRF) : l'URL publique et les adresses locales du port publié.
  export DEMO_ORIGINES="${DEMO_ORIGINES:-$DEMO_PUBLIC_URL,http://localhost:$DEMO_PORT,http://127.0.0.1:$DEMO_PORT}"
  # Passkey : l'identifiant doit être un nom de domaine (une adresse IP ne convient pas ; localhost = défaut du labo).
  if [ -z "${DEMO_RP_ID:-}" ] && [[ "$hote" == *[a-zA-Z]* ]] && [ "$hote" != localhost ]; then
    export DEMO_RP_ID="$hote"
  fi
  export DEMO_UID="${DEMO_UID:-$(id -u)}"
  export DEMO_GID="${DEMO_GID:-$(id -g)}"
}

trouver_demo_dir() {
  local candidats=()
  if [ -n "${DEMO_DIR:-}" ]; then candidats+=("$DEMO_DIR"); fi
  candidats+=("$RACINE/demo" "/mnt/project-files/demo")
  local d
  for d in "${candidats[@]}"; do
    if [ -f "$d/generateur/generer_demo.py" ]; then
      DEMO_DIR="$(cd "$d" && pwd)"; export DEMO_DIR; mkdir -p "$DEMO_DIR/donnees"; return 0
    fi
  done
  echec "dossier de démo introuvable (il doit contenir generateur/) ; l'indiquer avec --demo-dir"
}

# Jour de la démo : aujourd'hui, ou le prochain jour ouvré (GNU date ou BSD date).
jour_ouvre() {
  local j="$1" n
  for _ in 1 2 3 4 5 6 7 8; do
    n="$(date -d "$j" +%u 2>/dev/null || date -j -f %F "$j" +%u)"
    if [ "$n" -le 5 ]; then echo "$j"; return; fi
    j="$(date -d "$j +1 day" +%F 2>/dev/null || date -j -v+1d -f %F "$j" +%F)"
  done
  echo "$j"
}

# --- étapes ------------------------------------------------------------------------------------------------
tirer_images() {
  info "Images (${DEMO_REGISTRY}, étiquette ${DEMO_TAG})"
  if ! compose pull; then
    local img manque=0
    for img in $(compose config --images); do
      docker image inspect "$img" >/dev/null 2>&1 || manque=1
    done
    if [ "$manque" = 0 ]; then
      echo "ATTENTION : téléchargement impossible ; on continue avec les images déjà présentes sur la machine."
      return 0
    fi
    cat >&2 <<MSG

Le téléchargement des images a échoué. Causes habituelles :
  - les paquets GHCR sont privés : « echo <jeton read:packages> | docker login ghcr.io -u <utilisateur> --password-stdin »
    (ou rendre les paquets scolia-demo-web et scolia-demo-seed publics dans les réglages du dépôt) ;
  - l'étiquette n'existe pas (images pas encore construites : voir l'onglet Actions, workflow « Images de démo »).
MSG
    exit 1
  fi
}

attendre_pile() {
  compose up -d --wait --wait-timeout "${1:-300}" "${@:2}"
}

diagnostic() {
  echo >&2
  echo "--- derniers journaux (web) ---" >&2
  compose logs --tail 40 web >&2 || true
}

generer_donnees() {
  info "Génération du jeu de données pour le $JOUR"
  # Sans la pile (ni base ni réseau) : la génération doit réussir AVANT qu'une base existante soit supprimée.
  docker run --rm --network none --user "$DEMO_UID:$DEMO_GID" -e PYTHONDONTWRITEBYTECODE=1 \
    -v "$DEMO_DIR:/demo" "$DEMO_REGISTRY/scolia-demo-seed:$DEMO_TAG" generer --jour "$JOUR"
}

charger_donnees() {
  info "Chargement en base (quelques minutes, rejouable)"
  local debut=$SECONDS
  compose run --rm -T seed charger
  echo "chargement terminé en $((SECONDS - debut)) s"
}

verifier_roles() {
  info "Vérification : chaque rôle se connecte"
  compose run --rm -T seed roles
}

resume() {
  local mdp
  mdp="$(sed -n 's/.*"mot_de_passe_unique": *"\([^"]*\)".*/\1/p' "$DEMO_DIR/donnees/00_hooks_demo.json" 2>/dev/null | head -n1 || true)"
  local version
  version="$(docker image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' \
    "$DEMO_REGISTRY/scolia-demo-web:$DEMO_TAG" 2>/dev/null || true)"
  info "Démo prête"
  cat <<MSG
Adresse            : ${DEMO_PUBLIC_URL}   (port publié sur ${DEMO_BIND}:${DEMO_PORT})
Comptes de démo    : prénom.nom@demo.scolia.invalid   (voir demo/GUIDE_UTILISATEUR.md)
  direction        : helene.vasseur@demo.scolia.invalid
  administrateur   : admin@demo.scolia.invalid
Mot de passe unique: ${mdp:-voir donnees/00_hooks_demo.json}
Données du jour    : ${JOUR:-inchangées}
Version des images : ${version:+sha-${version:0:12} (figer pour la démo : --tag sha-${version:0:12})}
Revérifier         : ./demo.sh roles        Arrêter : ./demo.sh arreter        Repartir de zéro : ./demo.sh installer --propre
MSG
}

installer() {
  local propre=0 generer=1
  JOUR=""
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --jour) JOUR="${2:?--jour attend AAAA-MM-JJ}"; shift 2 ;;
      --propre) propre=1; shift ;;
      --demo-dir) DEMO_DIR="${2:?--demo-dir attend un dossier}"; shift 2 ;;
      --tag) DEMO_TAG="${2:?--tag attend une étiquette}"; shift 2 ;;
      --sans-generer) generer=0; shift ;;
      *) echec "option inconnue : $1 (voir ./demo.sh --aide)" ;;
    esac
  done
  if [ -n "$JOUR" ] && ! [[ "$JOUR" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then echec "--jour attend AAAA-MM-JJ"; fi
  verifier_prerequis
  charger_reglages
  trouver_demo_dir
  if [ "$generer" = 1 ]; then
    if [ -z "$JOUR" ]; then JOUR="$(jour_ouvre "$(date +%F)")"; fi
    local n
    n="$(date -d "$JOUR" +%u 2>/dev/null || date -j -f %F "$JOUR" +%u)"
    if [ "$n" -gt 5 ]; then echo "ATTENTION : $JOUR est un week-end, l'écran « Aujourd'hui » sera vide."; fi
  else
    JOUR=""
  fi
  # Ordre voulu : tout ce qui peut échouer (images, génération) passe avant la suppression de la base.
  tirer_images
  if [ "$generer" = 1 ]; then generer_donnees; fi
  if [ "$propre" = 1 ]; then
    info "Base vierge : suppression des volumes de la démo"
    compose down -v --remove-orphans
  fi
  info "PostgreSQL et proxy"
  attendre_pile 120 reseau db
  charger_donnees
  info "Serveur web"
  attendre_pile 300 web || { diagnostic; echec "le serveur web n'est pas devenu sain"; }
  verifier_roles || { diagnostic; echec "au moins un rôle ne se connecte pas"; }
  resume
}

# Démarrage à vide (CI) : la pile répond, les migrations passent, le paquet web est servi, les mauvais identifiants
# sont refusés. N'exige ni jeu de données ni dossier de démo.
smoke() {
  verifier_prerequis
  charger_reglages
  export DEMO_DIR="${DEMO_DIR:-$ICI}" # le service seed n'est pas lancé ; le montage n'a pas besoin d'exister
  info "Démarrage à vide (étiquette ${DEMO_TAG})"
  compose up -d --wait --wait-timeout 420 reseau db web || { diagnostic; echec "la pile ne devient pas saine"; }
  # L'antivirus démarre à part : la démo reste utilisable sans lui (les fichiers déposés attendent en quarantaine).
  compose up -d clamav || echo "Antivirus indisponible : les fichiers déposés resteront en quarantaine." >&2
  local base="http://127.0.0.1:${DEMO_PORT}" code ok=1
  for chemin in /health /pkg/ent-web.js /pkg/ent-web.css; do
    code="$(curl -s -o /dev/null -w '%{http_code}' "$base$chemin")"
    if [ "$code" = 200 ]; then echo "OK  $chemin"; else echo "KO  $chemin (HTTP $code)"; ok=0; fi
  done
  code="$(curl -s -o /dev/null -w '%{http_code}' -X POST -H 'Content-Type: application/json' \
    -d '{"email":"inconnu@demo.scolia.invalid","password":"x","etablissement_id":"00000000-0000-0000-0000-000000000000"}' \
    "$base/auth/login")"
  case "$code" in 400|401|403) echo "OK  mauvais identifiants refusés (HTTP $code)" ;; *) echo "KO  /auth/login (HTTP $code)"; ok=0 ;; esac
  [ "$ok" = 1 ] || { diagnostic; echec "contrôles à vide en échec"; }
  echo "pile à vide saine"
}

# --- aiguillage --------------------------------------------------------------------------------------------
cmd="${1:-installer}"
if [ "$#" -gt 0 ]; then shift; fi
case "$cmd" in
  installer|install) installer "$@" ;;
  roles)
    verifier_prerequis; charger_reglages
    while [ "$#" -gt 0 ]; do case "$1" in --demo-dir) DEMO_DIR="${2:?}"; shift 2 ;; *) echec "option inconnue : $1" ;; esac; done
    trouver_demo_dir; verifier_roles ;;
  charger)
    verifier_prerequis; charger_reglages
    while [ "$#" -gt 0 ]; do case "$1" in --demo-dir) DEMO_DIR="${2:?}"; shift 2 ;; *) echec "option inconnue : $1" ;; esac; done
    trouver_demo_dir; attendre_pile 120 reseau db; charger_donnees ;;
  etat) verifier_prerequis; charger_reglages; export DEMO_DIR="${DEMO_DIR:-$ICI}"; compose ps ;;
  logs) verifier_prerequis; charger_reglages; export DEMO_DIR="${DEMO_DIR:-$ICI}"; compose logs --tail 200 -f "$@" ;;
  arreter) verifier_prerequis; charger_reglages; export DEMO_DIR="${DEMO_DIR:-$ICI}"; compose down --remove-orphans ;;
  reinit)
    [ "${1:-}" = "--oui" ] || echec "reinit supprime la base et les fichiers de la démo : relancer avec --oui"
    verifier_prerequis; charger_reglages; export DEMO_DIR="${DEMO_DIR:-$ICI}"; compose down -v --remove-orphans ;;
  smoke) smoke ;;
  aide|-h|--help|--aide) sed -n '2,24p' "$0" ;;
  *) echec "commande inconnue : $cmd (./demo.sh aide)" ;;
esac
