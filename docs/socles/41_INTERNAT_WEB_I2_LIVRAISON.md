# Socle 41 : internat web, appels de la nuit (livraison)

Statut : implémenté et testé en unitaire (logique pure) ; non validé en navigateur.

- Client : `ent-web-api/src/internat.rs` (appels, ouverture, vue, pointage, clôture, validation, cas de la nuit).
- Écrans : `/web/internat` (ouvrir un appel, appels de la nuit, cas) et `/web/internat/appels/:id` (vue par chambre, pointage par marque, clore, valider).
- Droits : entrée de menu pour `internat.lire` ou `internat.appel` ; le serveur reste juge.
- Élève protégé : jamais nommé à l'écran (testé).
- Écart connu : pas de « tous présents » par chambre, la ligne ne porte que le code de chambre.

## Suite : à traiter et présents de la nuit

- `/web/internat/demandes` : absences annoncées et sorties demandées en attente. Gestes selon l'état renvoyé (accepter, refuser, autoriser, retard accepté ou refusé, arbitrage d'une opposition). Un refus exige un motif, lu par la famille. Le serveur reste juge (qui décide, qui tranche).
- `/web/internat/presents` : liste des présents de la nuit par zone, horodatée, élèves à chercher en premier ; liste limitée au périmètre signalée comme telle ; élèves protégés jamais nommés.
- Non couvert : demande d'une sortie ou d'une absence (côté famille), correspondants, tiers, sorties de groupe, liaison, événements, rentrée, exercices d'évacuation.

## Suite 2 : la nuit et la rentrée (lecture seule)

- `/web/internat/nuit` : sorties courtes encore attendues, faits de liaison avec le jour, événements déclarés ; chaque bloc dit sa propre erreur. Un événement hors de la portée de l'acteur n'apparaît que comme accusé minimal ; le texte libre de liaison n'est montré que s'il est rendu par le serveur.
- `/web/internat/rentree` : capacité des lits par unité à la date du jour et tableau de rentrée par année (logé, à reconduire, installation à réserver).
- Toujours non couvert : saisie de la liaison et des événements, demande de sortie par la famille, correspondants et tiers, sorties de groupe, répartition, reconductions et clôture d'année, exercices d'évacuation.
