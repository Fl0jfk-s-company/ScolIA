# Socle 24 : « Répartition de paiement » sur mobile (livraison)

Module mobile « Répartition de paiement » (famille, Android et iOS), ordre d'affichage 174. Aucune route serveur ajoutée
(`ent-api/src/finances_comptes.rs`, routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : écart web/mobile relevé le 2026-12-25 |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`RepartitionsPaiementTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet

Lire les changements de payeur qui attendent la réponse du payeur connecté (élève, catégorie, date d'effet, **sa** part, nombre
d'autres payeurs), les accepter ou les refuser après confirmation.

## Routes (contrat `routes.d/repartitions_paiement.txt`)

`GET /finances/famille/designations-a-accepter`, `POST /finances/designations/{groupe}/accepter`, `POST …/refuser`.

## Règles

Le serveur cloisonne (jamais l'identité ni la part des autres payeurs) et juge tout. La répartition ne s'applique que lorsque tous
les payeurs désignés ont accepté. Rien en cache hors ligne.

## Reste sur le web

Demande d'une répartition (`POST /finances/famille/demande-repartition`, non proposée non plus dans l'écran web famille) et dépôt
d'une pièce justificative.
