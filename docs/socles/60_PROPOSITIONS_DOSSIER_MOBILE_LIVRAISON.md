# Dossier élève : « Corriger le dossier de mon enfant » sur mobile, famille et élève majeur (livraison)

Module mobile (famille et élève, Android et iOS), ordre d'affichage 159. Aucune route serveur ajoutée
(`ent-api/src/eleve_propositions.rs`, lot E5, routes déjà utilisées par l'écran web « Informations de mon enfant »).

| Étape | État |
|---|---|
| Découvert | oui : aucun client mobile des routes `/eleves/{id}/propositions*` (2026-12-25) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`PropositionsDossierTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet
Voir les informations que l'établissement ouvre à la famille (`GET /eleves/{id}/propositions/champs`), proposer une nouvelle valeur
(texte, date, sexe, prénoms, comme l'écran web), avec précision facultative et confirmation ; suivre ses demandes (en attente, acceptée,
refusée avec le motif lisible, prise en compte) ; retirer une demande encore en attente. Une proposition n'est jamais une modification
directe : le secrétariat décide.

## Règles
Seuls les champs sans pièce justificative se proposent (comme sur l'écran web) : l'état civil, qui exige une pièce, reste sur le web.
Le serveur juge le lien, la majorité de l'élève, les champs ouverts, et valide la valeur ; son refus se dit en une phrase. La clé
d'idempotence dépend de l'élève, du champ, de la valeur et de la précision (`propose-dossier:{élève}:…`) ; le retrait a sa clé
(`retrait-proposition:{id}`). Rien en cache hors ligne.

## Reste sur le web
Dépôt de pièce justificative, corrections d'état civil, photo d'identité, coordonnées vérifiées par code (déjà dans « Mes
coordonnées »), traitement par le secrétariat.
