# Socle 22 — lot C3c : projets du bilan périodique (livraison)

CMP-116 (déclarer EPI, AP, parcours), CMP-145 (rattacher les élèves). Migration 2451 : `cmp_projet`, `cmp_projet_cours`, `cmp_projet_eleve`.
Routes : `POST/GET /competences/projets`, `POST /competences/projets/{id}/cloture`, `POST /competences/projets/eleves`, `GET /competences/eleves/{id}/projets`.
Droits : déclarer = personnel ; rattacher = direction/administrateur ou personnel autorisé à évaluer l'élève ; lire = `competences.lire` sur l'élève.
Règles : jamais de suppression (clôture par `au`), année et élève immuables, rattachement borné par les dates du projet, idempotent.
Reste (C3d) : état de préparation et aperçu du bilan ; appréciation de projet ; droit dédié `competences.projet_declare`.
