# RGPD : « Mes droits sur mes données » sur mobile, famille et élève (livraison)

Module mobile (famille et élève, Android et iOS), ordre d'affichage 163. Aucune route serveur ajoutée
(`ent-api/src/rgpd_droits.rs`, lot G3a, routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : aucun client mobile de `GET`/`POST /rgpd/mes-demandes` (2026-12-25) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`DroitsDonneesTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet
Suivre ses demandes (référence, état, droits demandés, date de réception, échéance, phrase d'avancement et résumé de la réponse écrits
par le serveur) ; en déposer une : pour soi (élève majeur ou mineur, famille) ou pour un enfant dont on est titulaire de l'autorité
parentale ; cocher les droits (accès, rectification, effacement, limitation, opposition, portabilité, qui a consulté) ; préciser en
texte libre ; confirmer. Aucune donnée personnelle n'est affichée, seulement l'état de la demande.

## Règles
Le serveur juge la qualité et le lien ; son refus est dit en une phrase neutre (jamais la cause). Les qualités qui exigent une pièce
(tiers, mandataire, parent sans autorité, représentant d'un majeur protégé) et la demande d'un ancien élève ou d'un personnel restent
au guichet. La clé d'idempotence dépend de la demande (qui, droits, précision) : un renvoi ne dépose pas deux demandes. Rien en cache
hors ligne.

## Reste sur le web
Dépôt sans compte (`POST /rgpd/demandes/sans-compte`), remise de l'extrait de données, effacement, et tout le guichet.
