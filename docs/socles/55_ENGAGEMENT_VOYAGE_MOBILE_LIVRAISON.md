# Voyages : « Autorisation de voyage » sur mobile (livraison)

Module mobile « Autorisation de voyage » (famille, Android et iOS), ordre d'affichage 172. Aucune route serveur ajoutée
(`ent-api/src/voyages_engagement.rs`, routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : l'appli disait « l'autorisation se fait sur le web » (écart relevé le 2026-12-25) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`EngagementVoyageTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet

Lire les sorties et voyages dont l'engagement attend la famille (enfant, dates, point de rendez-vous), autoriser ou refuser la
participation après confirmation. Le serveur juge le lien parent-enfant, l'ouverture de la sortie et `signable`.

## Routes (contrat `routes.d/engagement_voyage.txt`)

`GET /voyages-engagements`, `POST /voyages/{id}/engagement/{participant}/signer` (`{"decision":"accepte"|"refuse"}`).

## Reste sur le web

Paiements, pièces, calendrier `.ics` et suivi côté établissement. Le texte « l'autorisation … se font sur le web » de l'écran
« Voyages » existant n'est pas modifié ici.
