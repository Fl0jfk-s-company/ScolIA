# Socle 4 : « Fiche de rentrée » sur mobile (livraison)

Module mobile « Fiche de rentrée » (famille, Android et iOS), ordre d'affichage 173. Aucune route serveur ajoutée
(`ent-api/src/fiche_rentree.rs`, routes A8 déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : écart web/mobile relevé le 2026-12-25 (aucune route « rentrée » côté mobile) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`FicheRentreeTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet

Pour chaque fiche ouverte (une par titulaire et année) : lire les sections demandées, répondre « rien n'a changé » en un geste ou
« ça a changé » avec une remarque (1 à 1 000 caractères), voir ce qui reste à confirmer, envoyer la fiche à l'établissement.

## Routes (contrat `routes.d/fiche_rentree.txt`)

`GET /fiche-rentree/mes-fiches`, `PUT /fiche-rentree/mes-fiches/{id}/sections/{section}`, `POST …/{id}/envoyer`.

## Règles

Le serveur décide de tout (droits, états, bornes) et revérifie l'envoi. Chaque réponse de section est enregistrée tout de suite (pas
de brouillon local). Rien en cache hors ligne. Le suivi par le secrétariat (campagnes, file, traitement) reste sur le web.
