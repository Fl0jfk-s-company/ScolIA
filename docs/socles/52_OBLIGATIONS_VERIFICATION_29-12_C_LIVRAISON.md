# Socle 52 : manque N2 de la vérification du 29-12 (lettre C)

Code non compilé ni exécuté par ce fil. Migration 8122.

## Fait
Sur l'écran des faits graves : rappel des incidents (types à vérifier, réglables) et des situations de harcèlement des 90 derniers jours sans fait noté, avec création en un geste et lien gardé. Aucun nom d'élève n'est repris ; la nature d'une situation sensible est masquée. Défaut : les types d'incident dont le code évoque violence, agression, arme, harcèlement, intrusion, sexuel ou menace.

## Non fait
Transmission au rectorat : l'ENT n'envoie rien (application « Faits établissement »).

## Essai ajouté
`fait_grave_note_depuis_un_incident_une_seule_fois`.

## Vérification après assemblage (29/12)

Les mentions « non compilé » ci-dessus datent de la rédaction. Ensuite, serveur, API et web (`ssr`) compilés ; essais ciblés de la base et essais de séparation et de contrat de l’API verts sur base locale neuve. Non vérifié : essais unitaires de `ent-api` et du web (mémoire), compilation `hydrate` (wasm), Android, iOS, navigateur.
