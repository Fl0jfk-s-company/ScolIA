# Socle 49 (paie) — livraison de RH19b : journal de paie et taxe sur les salaires

Migration 3071, moteur pur `ent-paie::taxes`, fonctions `ent-db`, routes, deux sections de l'écran `/web/paie/conges-arrets`. Pas de mobile (administration, D-003).

## Journal de paie

`GET /paie/calculs/{id}/journal` (`paie.bulletins.lire`, calcul **validé** seulement) : totaux par rubrique et par nature lus aux lignes des bulletins, avec les totaux (brut, cotisations salariales et patronales, prélèvement à la source, net à payer, coût employeur). **Rien n'est saisi ni conservé à part** : le journal égale les bulletins par construction. Deux contrôles de concordance (cotisations des lignes contre totaux des bulletins) listent les écarts à examiner.

- **Non fait** : écritures comptables par compte et transmission au 48 (schéma comptable à faire valider par un expert-comptable) ; paiement des organismes (dépend du lot de virement 48 CG7).

## Taxe sur les salaires (migration 3071)

- `ent_paie_taxe_salaires` : chaque calcul annuel d'un employeur, **agrégé** (aucune ligne par personne), en ajout seul. +1 table avec RLS, registre +1, geste `taxe_salaires_calculee`, aucune action nouvelle.
- Barème par tranches appliqué à la rémunération annuelle brute **de chaque salarié** (somme des bruts des bulletins validés de l'année), après le coefficient d'assujettissement saisi par l'employeur, puis abattement déduit de la taxe brute. Fonction pure testée.
- **Référentiel** : les trois taux (4,25 %, 8,5 %, 13,6 %, CGI art. 231) sont déposés à l'état « saisi ». **Seuils des tranches, abattement des associations et coefficient ne sont pas déposés** (valeurs indexées chaque année ou propres à l'employeur) : le calcul refuse tant qu'ils ne sont pas saisis et validés par une autre personne (R-RH53).
- Routes : `GET` et `POST /paie/employeurs/{id}/taxe-salaires`.

## État

- **Implémenté** : journal, calcul de la taxe, écran web.
- **Testé** : barème (2 tests purs), écran ; tests `ent-db` (droits, bornes, refus) et HTTP (401, 403) écrits, exécutés par la CI.
- **Non fait** : déclaration annuelle 2502 et versements (échéances à confirmer, Q-RH27), exclusions de la base, prorata d'assujettissement calculé (saisi par l'employeur).
- **À faire valider par l'expert paie ou comptable** : application du barème par salarié, base = brut annuel, abattement déduit de la taxe, coefficient d'assujettissement, seuils et abattement de l'année.
