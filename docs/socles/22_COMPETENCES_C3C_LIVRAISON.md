# Socle 22 — lot C3c : projets du bilan périodique (livraison)

CMP-116 (déclarer EPI, AP, parcours), CMP-145 (rattacher les élèves). Migration 2453 : `cmp_projet`, `cmp_projet_cours`, `cmp_projet_eleve`.
Routes : `POST/GET /competences/projets`, `POST /competences/projets/{id}/cloture`, `POST /competences/projets/eleves`, `GET /competences/eleves/{id}/projets`.
Droits : déclarer = `competences.projet_declare` (direction, administrateur, professeurs) ; clore = l'auteur, un professeur d'un des cours du projet ou la direction ; rattacher et lire les projets d'un élève = direction/administrateur ou `competences.evaluer` sur l'élève.
Règles : `du` et `au` d'un projet (déclaration et clôture) restent dans l'année scolaire ; jamais de suppression (clôture par `au`), année et élève immuables, rattachement borné par les dates du projet, idempotent. La clôture garde qui et quand, est définitive, arrête les rattachements ouverts et est refusée si un rattachement commence après elle. Un projet n'apparaît qu'une fois par élève, fiches absorbées comprises.
Reste (C3d) : état de préparation et aperçu du bilan ; appréciation de projet ; correction d'une clôture saisie par erreur.
