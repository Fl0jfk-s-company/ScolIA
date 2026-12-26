# « Mes liens à confirmer » sur mobile, famille (livraison)

Module mobile (famille, Android et iOS), ordre d'affichage 153. Aucune route serveur ajoutée (`ent-api/src/dossier.rs`, socle 2, lot A0,
`GET /dossier/mes-liens-en-attente` et `POST …/{id}/reponse`, routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : aucun client mobile de ces routes (2026-12-26) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`LiensEnAttenteTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet
La personne que l'établissement a déclarée responsable d'un élève (invitation, saisie du secrétariat ou inscription) voit « Vous êtes
déclaré(e) responsable de Léa M. (mère) » et confirme ou refuse (« Ce n'est pas moi »). Chaque réponse passe par une fenêtre de confirmation,
car elle ouvre ou non l'accès au dossier d'un enfant.

## Règles
Aucun accès n'est ouvert avant la réponse ; le serveur juge que le lien est bien celui de la personne connectée et prévient l'établissement en
cas de refus. L'appli ne montre que le prénom et l'initiale du nom de l'élève, comme le serveur les rend. Clé d'idempotence par lien et par
réponse. Rien en cache hors ligne.

## Reste sur le web
La confirmation au guichet par le secrétariat (pièce d'identité) et la gestion des responsables.
