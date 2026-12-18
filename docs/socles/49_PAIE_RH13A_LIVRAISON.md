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
- **Non fait** : subrogation dans la paie (bloquante) ; convention collective EPNL chapitre 7 (règles non connues, à saisir quand sourcées) ; prévoyance ; temps partiel thérapeutique.
- **À faire valider par l'expert paie** : méthode de retenue de chaque nature, salaire d'un jour = mensuel sur 30, jours fériés, base de calcul du maintien (brut de référence).

## RH13c : maintien légal au bulletin (migration 3070)

- **Arrêts déclarés** (`ent_paie_arret`) : dates et origine professionnelle ou non, aucune donnée médicale ; annulables ; pas de chevauchement ; jamais pour sa propre paie. Routes `GET` et `POST /rh/salaries/{id}/arrets`, `POST /rh/arrets/{id}/annuler`. Gestes de journal `arret_declare`, `arret_annule`. Compteurs : +1 table avec RLS, registre +1.
- **Branchement** : une absence dont la nature a la règle « maintien légal » ajoute au bulletin une prime « maintien_legal » (soumise à cotisations), égale au complément dû par l'employeur : garanti (90 % puis deux tiers) moins les IJSS du mois, par arrêt, d'après les jours d'arrêt du mois et ceux déjà écoulés. La retenue de l'absence reste calculée par la méthode de sa nature.
- **Le calcul se bloque** (liste des blocages de l'aperçu) si : aucun arrêt déclaré ce mois-là, aucun relevé d'IJSS du mois (le complément serait surévalué), IJSS avec subrogation (traitement au bulletin À CONFIRMER par l'expert paie), valeurs du maintien non validées au référentiel.
- **Hypothèses À CONFIRMER par l'expert paie** : salaire d'un jour = mensuel sur 30 ; IJSS réparties au prorata des jours du relevé ; maintien soumis à cotisations ; convention EPNL non codée.
- **Écran web** : section « Arrêts déclarés » de `/web/paie/conges-arrets`.
