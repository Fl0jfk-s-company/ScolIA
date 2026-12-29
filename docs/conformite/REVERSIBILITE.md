# Plan de réversibilité (socle 9, lot X19)

Un établissement qui s'en va doit repartir avec ses données, lisibles sans ScolIA.

## Ce qui existe
- **Paquet de l'établissement** (ITP-57, première version) : `/web/exports/officiels`, droit `echanges.reversibilite`
  (direction). Un ZIP par partie : élèves et scolarité ; responsables, foyers et adresses ; structure et personnels ;
  appels, absences et retards ; évaluations et bulletins ; finances et comptabilité. Un fichier JSON Lines par table, un
  manifeste (colonnes, types, colonnes retirées) et un mode d'emploi. Tracé, jamais conservé sur le serveur.
- Par élève : `GET /eleves/{id}/reversibilite.json`.
- Listes CSV, annuaire OneRoster et SDS, fichiers de travail des livrets, exports comptables.

## Choix faits
- Les tables sont choisies une à une (`ent-db/src/reversibilite.rs`) : la direction n'obtient par ce paquet rien qu'elle
  n'ait le droit de lire.
- Pas de chiffrement de l'archive ni de lien : téléchargement direct par la session de la direction. Un format chiffré
  propriétaire gênerait la reprise.

## Ce qui manque
- Santé, suivi psychologique et social, messagerie, vie démocratique, paie, comptes : à sortir par des gestes dédiés, avec
  leurs propres droits.
- Les fichiers joints (documents, photos) et les champs chiffrés ; les notes privées des professeurs (EVA-137).
- Adresses protégées, interdictions et mesures de confidentialité : à reporter à la main, le mode d'emploi et l'écran le disent.
- Les autres domaines (stages, voyages, périscolaire, restauration, internat, inscriptions, discipline, emploi du temps).
- Les délais et le coût contractuels (contrat d'abonnement, socle 28).
