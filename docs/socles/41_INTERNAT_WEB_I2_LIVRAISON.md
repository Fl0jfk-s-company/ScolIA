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

## PR 2 : gestes et saisie

Chaque geste qui engage passe par une confirmation (`BoutonConfirme`) ; le serveur reste juge des droits, des accords et des périmètres.

- `/web/internat/rentree/gestes` : reconductions (aucune tacite), répartition proposée puis acceptée chambre par chambre, clôture d'année (confirmation, ne se défait pas).
- `/web/internat/saisie` : fait de liaison (élève choisi parmi les présents, code, texte sans information de santé) et déclaration d'événement ; sur `/web/internat/nuit`, gestes « à revoir », « signaler au professeur principal », transmettre un événement, demander une intervention.
- `/web/internat/groupes` et `/groupes/:id` : sorties de groupe (brouillon, soumission, décision de la direction avec motif codé, annulation, invitation d'un élève, appels de départ et de retour, clôture avec bilan).
- `/web/internat/exercices` : exercices à faire par bâtiment, registre sur douze mois, enregistrement (évacuation, confinement, alerte réelle).
- `/web/famille/internat` : la famille annonce une absence (régularisation avec motif si la nuit est passée), demande une sortie seule, annule, voit correspondants et tiers autorisés en lecture. Entrée de menu pour les comptes famille.

- `/web/internat/personnes` : désigner ou suspendre un correspondant et poser un tiers autorisé, avec le sélecteur réutilisable `SelecteurPersonneRecuperation` (`composants_metier/personnes_recuperation.rs`, contacts autorisés du socle 4, titulaires avec autorité parentale).
- Famille : opposition d'un titulaire, accord ou refus d'une sortie de groupe ; côté établissement, accord reçu hors ligne (canal et date) par participant.
- `/web/internat/temps` : temps du soir (études, activités), création, annulation, inscriptions, pointage, absence à l'étude.
- Famille : saisie des vœux de cohabitation (camarades de classe internes, prénom et nom seulement, serveur juge) ; gestes de rentrée : vœux en lecture (réciprocité) et séparations demandées, avec retrait confirmé.

Non couvert, à traiter plus tard : saisie des vœux par la famille (demande un choix d'élèves de la classe), remplacement d'un accompagnateur, masquer un fait de liaison (motif codé), vigilances, réservations d'installation côté famille.
