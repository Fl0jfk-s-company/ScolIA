# Demandes d'emploi du temps sur mobile, professeur et adjoint (livraison)

Module mobile (personnel, Android et iOS), ordre d'affichage 280. Aucune route serveur ajoutée (`ent-api/src/edt_t13.rs`, socle 10, lot T13,
routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : aucun client mobile de `/edt/demandes*` (2026-12-26) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`DemandesEdtTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet
- **Professeur** (`edt.demande_faire`) : voir ses demandes (déplacement, échange, salle, rattrapage) avec leur état ; retirer celle qui n'est pas
  décidée ; répondre à l'échange qu'un collègue lui propose (accepter, refuser). Les échanges à traiter passent en premier.
- **Adjoint** (`edt.demande_traiter`) : voir la file, accepter en un geste, refuser avec un motif obligatoire que le professeur reçoit. Si
  l'emploi du temps ne peut pas être modifié (salle occupée, classe déjà en cours), la demande reste en attente et les conflits sont listés
  (bloquant ou à vérifier), comme sur le web.

## Règles
Le serveur refait tous les contrôles à l'acceptation, juge le droit et dit si la modification est appliquée. L'appli n'applique aucune règle
métier : elle affiche, envoie et rend les messages du serveur. Les clés d'idempotence suivent la demande et le geste (décision et motif,
retrait, réponse à l'échange). Rien en cache hors ligne.

## Reste sur le web
Déposer une demande (choix de la séance et du nouveau créneau), le réglage « salle acceptée automatiquement ».
