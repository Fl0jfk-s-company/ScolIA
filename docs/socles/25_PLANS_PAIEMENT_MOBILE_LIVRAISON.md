# Socle 25 : « Plan de paiement » sur mobile (livraison)

Module mobile « Plan de paiement » (famille, Android et iOS), ordre d'affichage 149. Aucune route serveur ajoutée : routes P6b déjà
utilisées par le web (`ent-api/src/paiements_plans.rs`).

| Étape | État |
|---|---|
| Découvert | oui : « Prélèvements » ne montrait les plans qu'en lecture seule, la signature « sur le web » |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`PlansPaiementTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet

- Demander un plan (foyer, 2 à 36 mensualités, date de la première), sans engagement tant qu'il n'est pas signé.
- Lire le texte exact d'un plan proposé et son échéancier, le signer (l'appli renvoie l'empreinte `texte_sha256` reçue du serveur,
  jamais recalculée) ou le refuser, après confirmation.

## Routes (contrat `routes.d/plans_paiement.txt`)

`GET /paiements/mes-plans`, `POST …/demande`, `POST …/{id}/signature`, `POST …/{id}/refus`.

## Règles

Le serveur décide de tout (payeur du foyer, montant, échéancier, statut). Les foyers proposés viennent de
`GET /finances/famille/accord-credit`. Rien en cache hors ligne.

## À noter

L'écran « Prélèvements » garde son bloc « Mon plan de paiement » en lecture seule et son libellé « signez ou refusez sur le site
web » : à harmoniser avec ce module lors d'une passe sur « Prélèvements » (fichier non touché ici).
