# Socle 14, lot AC0 « registre des visiteurs » : livraison

**Date :** 2026-12-05. **Conception :** `docs/socles/14_ACCUEIL_SURETE.md`. **Statut :** implémenté, 6 tests de base exécutés en local (Postgres 16) ; ni validé par Florian, ni prêt pilote. **Frontend :** non touché. **Migration :** 2280 (plage 2280–2299). `MIGRATION_TAG` inchangé (6434).

## 1. Livré

* **Migration 2280** : `ent_accueil_visite` (arrivée, départ, anonymisation ; déclencheur : pas de suppression, le départ une seule fois, l'identité ne change que par l'anonymisation définitive) et `ent_accueil_lecture` (journal en ajout seul). RLS, `BEFORE TRUNCATE`, fonctions avec `search_path` fixé.
* **Routes** : `POST /accueil/visites` (201), `POST /accueil/visites/{id}/depart` (corps facultatif `depart_a`), `GET /accueil/visites/presents`, `GET /accueil/visites?du=&au=`. Réponses nominatives en `Cache-Control: no-store`.
* **Droits** : `accueil.visiteurs` et `accueil.registre` (Action::TOUTES 329 → 331), portée établissement.
* **Événements** : `accueil.visite_arrivee`, `accueil.visite_depart` (agrégat `Accueil`), sans nom ni organisme.
* **Tâche planifiée** horaire : anonymisation des visites de plus de 6 mois (`accueil_tache`).

## 2. Tests

`tests_accueil_ac0` (6) : cycle arrivée / départ et événements sans nom ; refus (nom vide ou à caractère de contrôle, motif, ni personne ni service, parent visité, badge, accompagnants) ; départ unique, avant l'arrivée, futur, inconnu, gardes SQL (suppression, modification, second départ, TRUNCATE) ; présents et « départ non enregistré » ; droits et journal, période ; anonymisation à 6 mois et irréversibilité. Tests unitaires du badge et des seuils. Les 6 scénarios ont été exécutés hors du test de crate : la compilation d'`ent-db` en mode test dépasse la mémoire de la machine de développement (13,8 Go), la CI les exécute.

## 3. Compteurs

RLS +2 (`tests_rls.rs`), registre des données +2, `SOURCES` / `NOMS_SOURCES` 130 → 131, tableau de `migrate.rs` +1 (fin de tableau, règle 38), événements +2.

## 4. Non fait (AC1 et suivants)

Avis à la personne visitée, rendez-vous attendus, export CSV, remise d'élève, PPMS, écrans, mobile.
