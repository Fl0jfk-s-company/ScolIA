# Plan de réversibilité (socle 9, lot X19) : proposition

Un établissement qui s'en va doit repartir avec ses données, lisibles sans ScolIA.

## Ce qui existe
- Par élève : `GET /eleves/{id}/reversibilite.json`.
- Par établissement : listes d'élèves et de responsables (CSV), annuaire OneRoster et SDS, fichiers de travail des livrets, exports comptables.
- Le registre des tables (`docs/REGISTRE_TABLES.md`) dit, pour chaque table, si elle entre dans l'export et quels fichiers elle référence.

## Ce qui manque (non implémenté)
- Le paquet complet de réversibilité (ITP-57) : toutes les tables exportables et les fichiers, en une archive chiffrée avec lien court.
- La reprise du format par un autre logiciel n'est garantie pour aucun domaine hormis l'annuaire.
- Les délais et le coût contractuels (contrat d'abonnement, socle 28).
