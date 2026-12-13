# Socle 49 (paie) — livraison de RH13a : absences, maintien de salaire, IJSS

Migration 3068, moteur pur `ent-paie::absences`, fonctions `ent-db`, routes, bloc « règles des absences » dans l'écran des variables. Pas de mobile (administration, D-003).

## Moteur pur (`ent-paie/src/absences.rs`, entiers seulement, aucun taux dans le code)

- **Retenue par méthode** : heures réelles, jours ouvrés ou jours calendaires, ramenées à des heures équivalentes pour que la retenue du moteur donne le montant de la méthode choisie. Jours ouvrés = lundi au vendredi, **jours fériés non déduits : À CONFIRMER**.
- **Maintien légal** en cas de maladie (art. L1226-1, D1226-1 à D1226-3 du Code du travail) : ancienneté minimale d'un an, carence de 7 jours (aucune en accident du travail ni maladie professionnelle), 90 % puis deux tiers de la rémunération brute, 30 jours chacun, plus 10 jours par période de 5 ans d'ancienneté au-delà d'un an, 90 jours au plus ; les IJSS sont déduites, le complément n'est jamais négatif.

## Données (migration 3068)

- `ent_paie_maintien_regle` : par nature d'absence, méthode de retenue et maintien (aucun, légal). **Aucune valeur par défaut** : choix de l'employeur sur avis de l'expert paie (À CONFIRMER).
- `ent_paie_ijss` : relevé d'IJSS (dates, montant, subrogation, date de réception), sans aucune donnée médicale ; jamais pour sa propre paie (R-RH41) ; pas de chevauchement.
- Valeurs légales du maintien déposées au référentiel daté à l'état « saisi » (7 valeurs, source citée) : appliquées seulement après validation par une autre personne.
- Compteurs : +2 tables avec RLS, registre +2, aucune action nouvelle.

## Routes

`GET` et `PUT /paie/regles-absences[/{nature}]`, `GET` et `POST /rh/salaries/{id}/ijss`, `POST /rh/ijss/{id}/percue`, `POST /paie/maintien/simulation`.

## Branchement au calcul (RH12c)

Une absence en jours est calculée selon la méthode de sa nature ; sans règle, elle bloque et se liste. Une nature dont le maintien est « légal » **bloque** le calcul : le maintien n'est pas encore versé au bulletin (simulation seulement), pour ne jamais payer à tort sans le dire.

## État

- **Implémenté** : moteur pur, règles, relevés d'IJSS, simulation, branchement des retenues.
- **Testé** : moteur pur (5 tests), écran (web) ; tests `ent-db` et HTTP écrits, exécutés par la CI.
- **Non fait** : versement du maintien et des IJSS au bulletin (suivi des jours d'arrêt d'un mois à l'autre, subrogation dans la paie) ; convention collective EPNL chapitre 7 (règles non connues, à saisir quand sourcées) ; prévoyance ; temps partiel thérapeutique.
- **À faire valider par l'expert paie** : méthode de retenue de chaque nature, salaire d'un jour = mensuel sur 30, jours fériés, base de calcul du maintien (brut de référence).
