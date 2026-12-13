# Socle 49 (paie) — livraison de RH13b : indemnité de congés payés et provision

Migration 3069, moteur pur `ent-paie::conges`, fonctions `ent-db`, routes. Pas d'écran ni de mobile dans ce lot (administration, D-003) : voir « Non fait ».

## Moteur pur (`ent-paie/src/conges.rs`, entiers seulement, aucune valeur réglementaire dans le code)

- **Indemnité de congés payés** (art. L3141-24 du Code du travail) : le plus favorable du **maintien de salaire** (salaire mensuel × jours pris ÷ diviseur du jour ouvrable) et du **dixième** de la rémunération brute de la période de référence, rapporté aux jours pris (dixième ÷ jours de droit annuel). À égalité, le maintien. Les deux montants et la base retenue sont conservés.
- **Provision** : solde de congés (compteur `cp`) valorisé au dernier salaire validé, plus les charges patronales au taux donné par l'employeur.

## Données (migration 3069)

- `ent_paie_cp_indemnite` : chaque calcul, en ajout seul (brut de référence, jours pris, maintien, dixième, montant retenu, base).
- `ent_paie_provision_cp` : provision à une date, **agrégée par employeur** (aucune ligne par personne), en ajout seul.
- Valeurs déposées au référentiel daté à l'état « saisi » : `cp_taux_dixieme` (L3141-24), `cp_jours_droit_annuel` (L3141-3), `cp_diviseur_jour_ouvrable` (**À CONFIRMER**). Elles ne servent qu'après validation par une autre personne (R-RH53) ; sinon le calcul refuse (conflit).
- Gestes de journal `indemnite_conges_calculee`, `provision_cp_calculee`. Compteurs : **+2 tables avec RLS**, registre +2, aucune action nouvelle (`paie.calculer`, `paie.bulletins.lire`).

## Routes

`GET` et `POST /rh/salaries/{id}/indemnite-conges` ; `GET` et `POST /paie/employeurs/{id}/provision-conges`. Jamais pour sa propre paie (R-RH41), jamais en cache.

## État

- **Implémenté** : moteur pur, calcul et conservation de l'indemnité, provision agrégée, routes.
- **Testé** : moteur pur (2 tests) ; tests `ent-db` (droits, bornes, refus, valeurs non validées) et HTTP (401, 403) écrits, exécutés par la CI.
- **Non fait** : versement de l'indemnité au bulletin, écrans web et mobile, suivi des jours de congés pris mois par mois, règles de la convention EPNL, congés de fractionnement et jours supplémentaires.
- **À faire valider par l'expert paie** : période de référence (1er juin au 31 mai), brut de référence = somme des bruts validés, diviseur de 26, taux de charges de la provision, jours ouvrables ou ouvrés.

## Écran web (ajouté)

Page `/web/paie/conges-arrets` (entrée « Arrêts et congés payés (paie) », droits de lecture ou de calcul de la paie) : relevés d'IJSS (saisie, rapprochement de la réception), indemnité de congés payés (calcul et historique), provision par employeur. Mobile : voir plus bas si livré.
