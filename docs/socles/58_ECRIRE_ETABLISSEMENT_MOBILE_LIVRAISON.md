# Messagerie : « Écrire à l'établissement » sur mobile, famille et élève (livraison)

Module mobile (famille et élève, Android et iOS), ordre d'affichage 161. Aucune route serveur ajoutée
(`ent-api/src/messagerie_m3.rs`, lot M3, routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : « Pour écrire un nouveau message, utilisez le web » ; aucun client mobile de `GET /messagerie/eleves/{id}/boites` ni de `POST /messagerie/boites/{id}/fils` (2026-12-25). `POST /messages/fils` (module « Écrire à une famille ») est le sens inverse : personnel vers famille |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`EcrireEtablissementTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet
Choisir l'enfant (famille) ou écrire pour soi (élève), voir les services joignables (libellé, délai de réponse visé, message d'accueil,
horaires et bandeau d'urgence du service choisi, « fermé en ce moment »), rédiger objet et message, confirmer, envoyer. La réponse
automatique d'un service fermé est affichée. Jamais la liste des membres d'un service (R-M26). Le serveur recalcule la matrice « qui
peut écrire à qui » et son refus est dit en une phrase.

## Règles d'écran
Objet 200 caractères au plus, message 20 000 (comme le serveur). Le texte reste à l'écran après un échec ; la clé d'idempotence
dépend du service, de l'élève et du texte (`ecrire-etablissement:{service}:{élève}:…`), donc un renvoi identique ne part pas deux
fois et un texte modifié est un autre message. Rien en cache hors ligne (préfixe `/messagerie/`).

## Reste sur le web
Pièces jointes, modèles de message, suivi du traitement par le service. Le texte « utilisez le web » de l'écran Messagerie existant
n'est pas modifié ici.
