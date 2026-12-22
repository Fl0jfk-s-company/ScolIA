# Socle 49 (paie) — livraison de RH12c : du mois arrêté au calcul

Migration 3067, fonctions `ent-db`, fonctions pures `ent-paie`, routes HTTP, bloc dans l'écran « Variables de paie du mois ». Pas d'écran mobile (tâche d'administration, D-003).

## Ce que fait le lot

`POST /paie/periodes/{id}/calcul` (droit `paie.calculer`) calcule la paie d'un mois **arrêté** à partir des variables **validées** de la période, au lieu de variables fournies à la main. Le calcul lui-même reste `paie_calculer_a` (tout ou rien, un seul calcul vivant par mois, validation par un autre compte).

| Variable de la période | Entrée du calcul |
|---|---|
| Heures supplémentaires (date de l'heure) | coupées **par semaine** : 8 premières heures puis le reste ; taux lus au référentiel (`majoration_hs`, tranches 1 et 2) |
| Heures complémentaires | coupées par rapport aux heures du contrat : jusqu'à `plafond_hc_legal`, puis le reste ; taux `majoration_hc` |
| Absence en heures | traitement lié à sa nature (`non_remuneree`, `arret`, `conge`) |
| Prime ou indemnité décidée par la direction | prime soumise |
| Retenue, acompte, avance | déduction sur le net |
| Indemnité de transport | somme non soumise |

## Ce qui bloque, et se liste (`GET /paie/periodes/{id}/apercu-calcul`)

Jamais de devinette : le calcul est refusé et l'aperçu liste, en clair, ce qui reste à traiter.

- une **nature d'absence non liée** à un traitement (`PUT /paie/liaisons-absences/{nature}`, journalisé) ;
- une **absence comptée en jours** (la méthode de retenue est le lot RH13a) ;
- une **valeur du référentiel non validée** (majorations, plafond) quand des heures sont à majorer ;
- une variable sans traitement de paie connu (mission, avantage en nature, entrée ou sortie, variable manuelle) ;
- heures négatives ou non entières au centième.

## Pures (`ent-paie/src/majorations.rs`)

`repartir_hs_hebdo` et `repartir_hc` : entiers seulement, aucun taux, testées. La taille de la tranche 1 des heures supplémentaires (8 heures par semaine) est une règle de structure (L3121-36), les taux restent au référentiel.

## État

- **Implémenté** : migration 3067 (1 table sous RLS, +1 au registre, aucune action nouvelle), serveur, routes, écran.
- **Testé** : fonctions pures (`ent-paie`), écran (web, 1099 tests) ; tests `ent-db` (liaisons, blocages) et HTTP écrits, exécutés par la CI seulement.
- **Non fait** : méthode de retenue en jours, maintien de salaire et IJSS (RH13a) ; taux de prélèvement à la source reçu (RH17) ; majorations de nuit, de dimanche et de jour férié (valeurs conventionnelles à saisir).
- **Hypothèse à faire valider par l'expert paie** : une prime ou indemnité décidée est traitée comme soumise à cotisations ; retenue, acompte et avance sont des déductions du net.

## Complément du 2026-12-22 : `POST /paie/calculs` suit la même règle

Le bouton « Calculer la paie » passait par `POST /paie/calculs`, qui calculait un mois non arrêté et sans ses variables (constaté en répétant la démo : décembre à 62 463 € brut au lieu de 62 773 €). La route appelle maintenant `paie_lancer_calcul_a` : elle retrouve la période de l'employeur pour le mois, refuse (409) si elle n'existe pas ou n'est pas arrêtée, refuse (422) des variables envoyées à la main, puis calcule comme `POST /paie/periodes/{id}/calcul`. La simulation garde ses variables libres. Test : `lancer_un_calcul_exige_le_mois_arrete_et_reprend_ses_variables`.
