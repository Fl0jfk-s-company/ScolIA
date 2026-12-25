# Socle 9 — lot X2b (première part) : différence à trois voies

- **Date :** 2026-12-06. **Conception :** `09_INTEROP.md` §6.6 (R-X8, Q-X8) et §6.7.
- **Statut :** logique pure codée et testée (9 tests de `differences`, 37 pour le crate). Aucune base, aucune migration (3904 non écrite), aucun branchement.

## Contenu (`ent-echanges::differences`)
- `classer(B, L, E)` : toute la table de vérité du §6.6, à partir des **empreintes** seulement : `nouveau`, `deja_aligne`, `ecart_initial`, `inchange`, `source_modifiee`, `correction_locale_maintenue` (rien n'est proposé, écart persistant ouvert), `convergence` (écart clos), `conflit` (arbitrage humain), `disparu` (jamais d'effacement), `source_videe` (toujours en revue humaine).
- `application_automatique` : seulement `nouveau` et `source_modifiee`, et **toutes** les conditions du §6.7 (source qui fait foi, modification locale permise, garde-fou de volume passé, règle active, pas de confidentialité renforcée).
- `b_devient_e` : B n'est jamais mis à jour à la réception, seulement quand la différence est décidée (acceptée, **refusée** — donc jamais reproposée tant que la source répète E —, ou appliquée par règle).

## Reste pour X2b
Migration 3904 (`ent_ech_difference`, `ent_ech_ecart` ; la valeur affichée d'un écart ouvert, chiffrée, pose la même question D-036 que la fiche canonique), ports `proposer` / `etat` / `retirer` des domaines (socles 2 et 4), journal des B par lot pour l'annulation, tests contre base (propriétés sur chaque ligne de la table).
