# Socle 42 « Sorties et voyages » — lot V5a « pendant la sortie » : livraison

Branche `claude/voyages-v5a` (empilée sur V9a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §15, VOY-126, VOY-169, VOY-185 à VOY-187, VOY-208, VOY-209, R-SV3, R-SV31.

**Statut : implémenté ; compilation vérifiée en local, tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Événements de terrain** (`POST /voyages/{id}/terrain`, `GET /voyages/{id}/terrain`) : point de situation, retard de retour (nouvelle heure **postérieure à la fin prévue**, obligatoire et exclusive à ce type), incident de transport, incident grave. Sortie `en_cours` seulement ; porteur, encadrant ou `voyages.valider`. Fait daté en **ajout seul** (migration 736). La trace au journal porte un nombre et l'indication « avis proposé / sans avis », jamais le texte libre.
- **R-SV3** : rien ne part vers les familles. `avis_propose` signale seulement qu'un avis est proposé à la direction ; un **incident grave ne propose jamais d'avis** (contrainte en base et au service).
- **Alerte « non remis »** (`GET /voyages/{id}/alerte-remise`, VOY-208/209) : sortie en cours, heure de retour (la plus tardive entre la fin prévue et les retards déclarés) + 30 minutes dépassée, au moins un participant pas encore remis. Elle rend des **nombres** (`restants`) pour la liste des présents en cas d'alerte, jamais un nom.
- **Réunion des parents** (`POST/GET /voyages/{id}/reunion`, VOY-126) : une réunion par sortie (date antérieure au départ, lieu), modifiable (version), planifiée par le porteur ou la direction avant le départ ; au journal.

## 2. Reste de V5 (non fait)

Envoi réel des avis (point, retard, retour et remise : R-N72, VOY-188) : attend la décision de la direction et le canal du socle 19 ; l'alerte n'émet pas encore de notification ni de tâche (le calcul est à la demande) ; réunion : rappel et convocation des familles (socle 19).

## 3. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 2** (`ent_sortie_terrain`, `ent_sortie_reunion`). Aucun fichier de routes ajouté. `MIGRATION_TAG` inchangé (736 < 6429). Migration 736 en fin de tableau (règle 38).

## 4. Tests

`tests_voyages_v5.rs` : événements refusés avant le départ et à un tiers, saisies invalides (type, texte vide, retard sans heure ou avant la fin, heure hors retard, avis sur incident grave), trois événements valides, ajout seul, aucune fuite du texte dans le journal ; alerte (pas avant l'heure, déclenchée après, repoussée par un retard, tiers refusé) ; réunion (tiers refusé, lieu vide, après le départ, version 1 puis 2, refus une fois en cours).
