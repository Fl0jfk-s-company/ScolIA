# Installation de démonstration (images CI + docker compose)

Monte l'ENT de démo sur une machine qui n'a que Docker : PostgreSQL 18, serveur web (ent-api + frontend Leptos), proxy,
chargement du jeu de données du jour et vérification que chaque rôle se connecte. Aucune compilation locale : les
images sont construites par la CI (`.github/workflows/demo-images.yml`) et publiées sur `ghcr.io/fl0jfk-s-company`.

```bash
cd ent-rust/deploy/demo
./demo.sh installer --jour 2026-12-21 --propre     # la veille : base vierge, données du jour, vérification
./demo.sh installer --jour 2026-12-21 --propre --tag sha-…   # le matin : la version répétée (affichée en fin d'installation)
./demo.sh roles                                    # revérifier à tout moment
./demo.sh arreter                                  # arrêter (les données restent) ; ./demo.sh reinit --oui les supprime
```

Le générateur est dans `demo/generateur/` (le jeu `donnees/` est régénéré avec `--jour`, jamais versé) ; `--demo-dir` désigne le dossier qui les
contient (défaut : `demo/` à la racine du dépôt, sinon `/mnt/project-files/demo`). Documentation complète, dépannage
et limites : `demo/README.md` du dossier partagé du projet.

| Fichier | Rôle |
|---|---|
| `demo.sh` | script unique (installer, roles, charger, etat, logs, arreter, reinit, smoke) |
| `docker-compose.yml` | `reseau` (nginx, seul port publié), `db` (PostgreSQL 18), `web`, `seed` (profil `outils`) |
| `Dockerfile.web`, `Dockerfile.seed` | empaquettent les binaires compilés par la CI (aucune compilation dans `docker build`) |
| `verifier_roles.py` | santé, paquet WebAssembly, mauvais mot de passe refusé, connexion + `/auth/me` par profil |
| `seed-entrypoint.sh` | sous-commandes de l'image seed : generer, verifier, charger, roles |

Sûreté : environnement `lab` (jamais `prod`), port publié sur 127.0.0.1 par défaut, PostgreSQL non exposé, envois de
courriel, SMS, notifications et banque en mode « à blanc » sans identifiant de fournisseur.
