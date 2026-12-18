# Socle 14, lot AC2 « remise d'un élève à une personne » : livraison

**Date :** 2026-12-05. **Empilé sur AC1 (PR 293), elle-même sur AC0 (PR 287).** **Statut :** implémenté ; 4 tests de base exécutés en local (Postgres 16) ; ni validé, ni prêt pilote. **Migration :** 2281. Frontend non touché.

* **R-AC9 Vérification** : la règle du socle 4 est **réutilisée, pas réécrite** (`ent_internat_remise` via `remise_sql_tx`) : titulaire avec autorité parentale, personne autorisée à récupérer, tiers autorisé ; une interdiction l'emporte toujours (toute la chaîne de fusions) ; une interdiction sans personne identifiée bloque toute remise.
* **R-AC10 Pièce vue** : sans pièce d'identité vue, rien n'est enregistré (422).
* **R-AC11 Refus tracés** : une remise refusée est enregistrée (ajout seul) et publiée (`accueil.remise_refusee`) ; la réponse ne donne que le verdict, jamais le motif ni le fondement de l'interdiction.
* **R-AC12** Un élève protégé caché au demandeur est introuvable ; événements : identifiants et codes (élève, personne, verdict, motif), jamais de nom.
* **Routes** : `GET /accueil/eleves/{id}/personnes-autorisees`, `POST /accueil/remises` (201 ; 403 si refusée), `GET /accueil/remises?du=&au=` (droit `accueil.registre`, journalisé).
* **Droit** `accueil.remise` (331 → 332) : administration, direction, vie scolaire, accueil. Événements `accueil.eleve_remis`, `accueil.remise_refusee`.
* **Migration 2281** : `ent_accueil_remise` (cohérence : remis ⇒ verdict favorable et pièce vue ; refusé ⇒ autre verdict), ajout seul, TRUNCATE interdit, RLS.

Un test a révélé un défaut corrigé dans ce lot : `ent_personne.prenom` est nullable (lecture en `COALESCE`).

Tests `tests_accueil_ac2` (4) : verdicts (autorisée, inconnue, interdiction nominative, interdiction sans cible), pièce obligatoire, refus tracé et ajout seul, droits et refus de forme. **Reste (AC3)** : sortie anticipée qui met à jour l'assiduité et prévient les responsables, régimes de sortie, PPMS.
