# Socle 4 (dossier administratif) : personnes autorisées de l'enfant sur mobile, livraison

**Date :** 2026-12-12. **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** cœur Kotlin testé en local ; Compose rejoué par la CI Android ; Swift non exécuté ici, rejoué par la CI iOS cœur et la passe Mac ; **non validé sur appareil**. Lot MB8c du plan mobile (MQ-211, en lecture).

Module **« Personnes autorisées »** (`Module.PERSONNES_AUTORISEES` / `.personnesAutorisees`), **famille** seulement.

| Besoin | Réalisation |
|---|---|
| Voir qui peut récupérer mon enfant et qui joindre en urgence | `GET /dossier/eleves/{id}/contacts`, un enfant à la fois (sélecteur commun) : nom, relation, statut, téléphone |

## Règles
- **Lecture seule.** Ajouter ou retirer une personne autorisée engage la sécurité de l'enfant : au secrétariat ou sur le web, l'établissement confirme chaque changement (message affiché).
- Une personne n'est dite « autorisée à récupérer l'enfant » que si la saisie est **validée** (`statut = valide`) ; une proposition non validée est signalée « en attente de confirmation ».
- Le serveur juge qui lit ; son refus s'affiche tel quel. Rien en cache hors ligne (coordonnées de tiers). Aucune fixture ni ligne dans `routes.txt`.

## Tests
Kotlin `PersonnesAutoriseesTest` (4), Swift `PersonnesAutoriseesTests` (miroir).
