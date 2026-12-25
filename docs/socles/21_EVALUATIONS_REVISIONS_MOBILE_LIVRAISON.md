# Socle 21 : demander la révision d'une note sur mobile (livraison)

Module mobile « Réviser une note » (élève et famille, Android et iOS). Aucune route serveur ajoutée : le mobile se branche sur
les routes V7 déjà utilisées par le web (`ent-api/src/evaluations_v7.rs`).

## Statut

| Étape | État |
|---|---|
| Découvert | oui : écart web/mobile relevé le 2026-12-25 (le relevé mobile lit `revision_possible` mais aucun écran ne permet de demander) |
| Implémenté | oui : cœur Kotlin et Swift, écran Compose et SwiftUI |
| Testé | cœur Kotlin (`RevisionsNotesTest`, `:core:test`) en local ; Swift et écrans Compose en CI (`mobile-ios-coeur`, `mobile-android`) |
| Validé / prêt pilote | non |

## Ce que l'appli permet

- Voir les notes de la période du jour que le serveur marque `revision_possible` et qui n'ont pas déjà une demande ouverte.
- Envoyer au professeur une demande de révision (message de 3 à 1 000 caractères), après confirmation.
- Lire ses demandes (en attente, réponse reçue, retirée) et la réponse du professeur.
- Retirer une demande restée ouverte, après confirmation.
- Famille : choix de l'enfant, uniquement s'il a le droit « voir les notes » ; élève : son propre compte.

## Routes (contrat `routes.d/revisions_notes.txt`)

- `GET /eva/v7/eleves/{id}/revisions`
- `POST /eva/v7/revisions` (clé d'idempotence par intention `revisions-notes-demander:<élève>:<évaluation>:<message>`)
- `POST /eva/v7/revisions/{id}/retirer` (réponse 204)

## Règles

- Le serveur décide de tout : lien parent-enfant, droit aux notes, note publiée, une seule demande ouverte par évaluation,
  longueur du message. L'appli grise « Envoyer » hors des bornes de longueur, sans remplacer le contrôle serveur.
- Aucune donnée gardée hors ligne (`/eva/v7/` est exclu du cache).
- Le relevé n'est lu que pour la période du jour (comme l'écran « Relevé expliqué ») ; une note d'une autre période se demande
  sur le web.
- Ordre d'affichage 177 (unique, avant « Notifications »).

## Reste sur le web / non couvert

- Réponse du professeur à une demande (côté personnel) : hors périmètre de ce lot.
- Simulation de note (élève) : non portée sur mobile.
