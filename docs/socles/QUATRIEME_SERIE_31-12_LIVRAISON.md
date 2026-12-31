# Quatrième série de petits lots (31 décembre 2026)

Branche `claude/project-thread-ffqfs2`. Migrations 7850 à 7853.

## Fait

| Lot | Contenu |
|---|---|
| 18 FO1 | Réglage « bloquer un texte non relu » (désactivé par défaut) ; « Signaler une erreur » et « Faire respecter mon refus » sur les accords de la famille |
| 18 FO4 | Modèle de formulaire anonyme « climat scolaire » |
| 16 M10 | Export pour plainte avec les pièces jointes (ZIP) ; réexamen d'une restriction sur Android et iOS |
| 31 AU5 | Semaine de rentrée sans règles d'assiduité (7 jours par défaut, 0 à 31) |
| 31 AU10, 40 R9 | Quatre indicateurs au pilotage : actions des automatisations, part jugée non pertinente, repas pris, restes par repas |
| 4 A4 | Relais de communication (information sans aucun droit, alerte si mineur) ; l'élève est invité à choisir le jour de sa majorité |
| 9 X4bis | Propositions d'adresse en préinscription et dans « Mes coordonnées » |

## Déjà fait avant la série

16 M9 (redistribution des fils au départ, avec successeur) : existe dans le web, écran de protection de la messagerie.

## Laissé de côté

| Point | Pourquoi |
|---|---|
| FO1 : délégataire image, gestion déléguée d'un objet | demande une preuve de qualité du délégataire et un droit par objet |
| FO4 : pouls des personnels | les formulaires n'ont pas de public « personnels » |
| FO4 : réponses anonymes perdues au redémarrage | contraire au choix de conception de l'anonymat ; limite documentée |
| R9 : préparation de la commission des menus | les plaintes et propositions qu'elle doit rassembler n'existent pas |
| R9 : signal « ne mange plus » au CPE | demande la présence en cours et une tâche planifiée propre |
| 9 X2a : divisions et matières | l'import des matières (X3) n'existe pas et les divisions demandent un écran de correspondance |

## Essais joués (ENT et correctifs de la contre-relecture repris)

`separation` 75/75, `recette_quatrieme_serie` 1/1, `recette_troisieme_serie` 1/1, essais web 2524 + 6 + 3, registre et migrations 20/20,
essais de fusion (`domain-eleve`) 6/6, cœur Android, clippy `ent-web-app` pour le navigateur sans avertissement.

## À vérifier à la contre-relecture

- Les essais `ent-db` en bibliothèque ne tournent pas sur ma machine (mémoire) : à jouer, notamment `tests_pilotage_pi1` (catalogue
  à 48), `tests_pilotage_pi7`, `tests_scolarite` (majorité), `tests_messagerie` (export), registre et fusion.
- L'application Android (module `app`) et iOS ne se compilent pas ici.
- `contrat/mobile/routes.d/messagerie_restriction.txt` ajouté sans fixtures dorées.
