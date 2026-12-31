# Lots « très petits » du recompte du 31 décembre : livraison

Source : `RECOMPTE_808_LOTS_2026-12-31.csv`. Sept lots codés.

| Lot | Ce qui est fait |
|---|---|
| 14 AS0 | Contrôle de sortie saisi après coup (motif, heure réelle, sept jours au plus). Migration 7843. |
| 17 AN12 | Horaires d'ouverture par écran du hall. Migration 7844. |
| 20 C1 | Quarantaine de la reprise du cahier, sur « Tenue et visa », avec classement des lignes. |
| 27 G1 | Trois catégories d'IBAN et `doublon.copie` au catalogue (version 2026-12-31-v3, durées à confirmer). |
| 36 SO3 | Signalement d'une inquiétude depuis l'appel, Android et iOS. |
| 45 CDI-287, CDI-280 | Alerte de consultation massive (migration 7845) et exemplaire de série resté chez un élève sorti du cours. |
| 13 D13 (DIS-281) | Liste CSV « à reporter dans Charlemagne » (direction), sans texte libre, lignes tracées. |

## Non fait
- 10 T2 : une séance pour un cours vacant demande un créneau sans professeur (`prof_user_id` obligatoire aujourd'hui),
  ce qui touche l'appel et toutes les lectures de l'emploi du temps : ce n'est pas un « très petit » lot.
- 23 B12, 36 SO9, 47 PI3 : laissés aux fils des bulletins et du pilotage. 42 V5 : complet avec le paquet 24.

## Vérifié en local
`recette_tres_petits` (4), registre et migrations de `ent-db-noyau` (20), essais web (2 533), cœur Android.
Non compilés ici : essais unitaires de `ent-db` (mémoire), application Android et iOS (CI).
