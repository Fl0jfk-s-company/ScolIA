# Socle 16 (messagerie) : écrire à la famille d'un élève sur mobile, livraison

**Date :** 2026-12-12. **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** cœur Kotlin testé en local ; Compose rejoué par la CI Android ; Swift non exécuté ici (CI iOS cœur, passe Mac) ; **non validé sur appareil**. Lot MB6c (MQ-120).

Module **« Écrire à une famille »** (`Module.ECRIRE_FAMILLE` / `.ecrireFamille`), **personnel** ayant `messagerie.eleve` et `eleves.annuaire` (le serveur juge la portée élève par élève).

| Étape | Réalisation |
|---|---|
| Choisir l'élève | recherche dans l'annuaire (`GET /eleves/liste`, déjà utilisé par la fiche élève allégée) |
| Voir qui recevra le message | `GET /messagerie/eleves/{id}/destinataires` : le **logiciel calcule** les destinataires par la matrice « qui peut écrire à qui » (un fil par foyer, élève majeur : l'élève lui-même) ; refus : message neutre sans cause |
| Écrire et envoyer | `POST /messages/fils` (`eleve_id`, `sujet`, `message`), **confirmation nominative** des destinataires, clé d'idempotence rejouée si l'issue est incertaine |

## Règles
- Les règles de destinataires restent **celles du serveur** (matrice, réglages, exclusions) : l'appli ne les recalcule pas. Les responsables exclus sont comptés, jamais nommés ; la cause d'un refus n'est pas affichée (R-M6).
- Aucun motif d'urgence hors plage calme depuis le mobile ; pièces jointes, modèles, programmation : web. Plafonds : objet 200, message 20 000 caractères.
- Rien en cache hors ligne. Aucune fixture ni ligne dans `routes.txt`.

## Tests
Kotlin `EcrireFamilleTest` (7), Swift `EcrireFamilleTests` (miroir).
