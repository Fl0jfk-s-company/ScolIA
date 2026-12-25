# Socle 42 « Sorties et voyages » — lot V9a « Ariane » : livraison

Branche `claude/voyages-v9a` (empilée sur V8a). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §8.2, VOY-125, R-SV10.

**Statut : implémenté ; compilation vérifiée en local, tests de base exécutés par la CI uniquement** ; non validé par Florian, non prêt pilote.

## 1. Livré

- **Déclaration Ariane** (`POST /voyages/{id}/ariane`, date et référence/justificatif ; `POST /voyages/{id}/ariane/retrait`, motif obligatoire ; `GET /voyages/{id}/ariane`) pour toute sortie **à l'étranger** avant le départ. Droit : porteur ou `voyages.valider`. Historique en **ajout seul** (migration 734, RLS) : la plus récente ligne fait foi. Pas de date future. Journal : `ariane_declaree`, `ariane_retiree`.
- **Garde R-SV10** : une sortie à l'étranger ne passe pas `prete` sans déclaration : à la confirmation de la liste (sortie ouverte) et à l'autorisation quand la liste est déjà confirmée. Les autres destinations ne sont pas concernées.

## 2. Reste de V9 (non fait)

AST pré-remplie (cerfa, VOY-237), pièces d'identité « vues » (VOY-199, socle 7), dossier préfecture des élèves de pays tiers (VOY-235), blocage d'un participant sous OST ou IST (VOY-198) : l'OST attend le port `personnes::opposition_sortie_territoire` du socle 4 (« à créer »). Exigence AST des participants : déjà portée par le lot V1.

## 3. Compteurs

`Action::TOUTES` inchangé. Tables avec RLS : base ENT **+ 1** (`ent_sortie_ariane`). Aucun fichier de routes ajouté (routes dans `voyages.rs`). `MIGRATION_TAG` inchangé (734 < 6429). Migration 734 en fin de tableau (règle 38), additive.

## 4. Tests

`tests_voyages_v9.rs` : sortie non étrangère refusée, confirmation de liste refusée sans déclaration, tiers et date future refusés, déclarée puis prête, retrait motivé, rien à retirer, ajout seul, parent refusé.
