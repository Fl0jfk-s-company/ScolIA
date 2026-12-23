# Socle 42 « Sorties et voyages » — lot V10a « programmation annuelle et indicateurs » : livraison

Branche `claude/voyages-v10a` (empilée sur V7a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §4, VOY-103, V10.

**Statut : implémenté ; compilation vérifiée en local (lib, tests, ent-api), tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Programmation annuelle** (migration 731, `ent_sortie_programmation`) : un projet de l'année (titre, forme, destination, public visé, objectifs, effectif prévu, budget prévisionnel global en centimes) proposé par un professeur (`voyages.creer`), décidé par la direction (`voyages.valider`) : valider ou refuser (motif obligatoire), avec date et référence de délibération du conseil d'administration dans le public. Modification tant que le projet est « proposé » (verrou de version), retrait par l'auteur ou la direction, rattachement d'un projet validé à la sortie réelle qui le réalise (même année, une sortie pour un seul projet) : état « réalisée ».
- **Historique** `ent_sortie_programmation_fait` en ajout seul (déclencheur), RLS posée sur les deux tables. Aucune donnée d'élève.
- **Indicateurs de pilotage** (`GET /voyages-indicateurs`) : sorties par état, participants, partis, taux de départ (points de base), coût moyen pondéré (dernier prix annoncé figé), aides nettes (seulement avec `voyages.argent`), état de la programmation et budget validé. Des nombres, jamais un nom.
- **API** : `GET|POST /voyages-programmation`, `POST /voyages-programmation/{id}` (modifier), `/decision`, `/retrait`, `/sortie`.

## 2. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 2** (`tests_rls.rs`). `MIGRATION_TAG` inchangé (731 < 6429). Migration 731 en fin de tableau (règle 38), additive.

## 3. Tests

`tests_voyages_v10.rs` : cycle proposition, modification (version périmée refusée), validation (professeur refusé), rattachement, unicité de la sortie ; refus motivé, projet décidé non modifiable, incohérence forme/destination, historique en ajout seul, parent écarté ; indicateurs à zéro sans division, aucun intitulé dans les indicateurs.

## 4. Reste

Écran Leptos de la programmation ; export du tableau de pilotage ; liaison automatique à la création d'une sortie.
