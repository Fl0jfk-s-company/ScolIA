# Cinquième série de petits lots (31 décembre)

## Livré

| Lot | Contenu | Migration |
|---|---|---|
| 18 FO4 | Les réponses anonymes en attente survivent à un arrêt normal du serveur : mélangées, scellées en un bloc par formulaire, sans horodatage ni lien avec une personne, relues puis effacées au redémarrage | 7854 |
| 40 R9 | Préparation de la commission des menus (plaintes et propositions avec suite) ; signal au CPE après N jours sans passage, désactivé par défaut | 7855 |
| 43 PS7 | Places réservées, place proposée avec un délai de réponse réglable (0 = attribution directe) | 7856 |
| 43 PS6 | État des sommes à facturer, relevé des heures des intervenants | 7856 |
| 35 IN9 | Personne de confiance : lit convocations et mesures, ne signe pas ; révocable ; réglage d'établissement | 7857 |

## Choix faits

- **Anonymat** : la file n'est écrite qu'à l'arrêt du serveur. Une écriture à chaque réponse aurait permis de relier une
  réponse à une personne par l'ordre des lignes. Un arrêt brutal (panne, `kill -9`) perd donc encore les réponses en
  attente.
- **Personne de confiance** : seule une personne déjà rattachée à l'élève par l'établissement, sans autorité parentale et
  avec un compte, peut être désignée. L'accès tombe si le lien, l'autorité du titulaire ou la minorité de l'élève
  disparaît. Elle ne lit ni relevé de décisions, ni avis de l'élève. Une fusion de fiches ne reporte pas la délégation.

## Laissé de côté

- Pouls des personnels (PRS-144) : la conception interdit de le coder avant que Q-P32 soit tranchée.
- Aide à l'inscription (PSC-232) : dépend du socle 26.
- Applications mobiles : l'acceptation d'une place proposée par la famille n'y est pas encore.
- 32 ET2 et 9 X2a : reportés à la demande du coordinateur.

## Vérifié ici

Compilation serveur et web, clippy wasm, tests du web, `recette_cinquieme_serie`.

## À jouer par la contre-relecture

Tests `ent-db` (mémoire insuffisante ici) : restauration, périscolaire, formulaires anonymes, registre, fusion.
