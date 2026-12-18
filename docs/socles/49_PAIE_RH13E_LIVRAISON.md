# Socle 49 (paie) — livraison de RH13e et RH13d : annualisation, maintien conventionnel EPNL

Migrations 3072 (maintien conventionnel) et 3073 (annualisation), moteur pur `ent-paie::annualisation`, fonctions `ent-db`, routes, section de l'écran `/web/paie/conges-arrets`. Pas de mobile (administration, D-003).

## Annualisation (RH13e)

- **Lissage** : une période d'annualisation déclarée (`ent_paie_annualisation`, annulable, sans chevauchement, jamais pour sa propre paie) signifie que le bulletin paie chaque mois le salaire de base du contrat, sans variable d'heures. C'est le comportement du calcul : aucune modification du moteur.
- **Régularisation de fin de période** (`ent_paie_regularisation`, ajout seul) : heures effectuées saisies, comparées aux heures dues = durée annuelle du référentiel (1 607 h déposées « saisi », À CONFIRMER) proratisée par l'horaire du contrat rapporté au temps plein. Résultat en **proposition** : heures en plus à payer majorées (majoration des heures supplémentaires, tranche 1), heures en moins constatées sans retenue, ou rien. **Rien n'est appliqué au bulletin** : le gestionnaire pose la variable correspondante (RH4) après avis de l'expert paie. Refusée avant la fin de la période.
- Routes : `GET` et `POST /rh/salaries/{id}/annualisations`, `POST /rh/annualisations/{id}/annuler`, `GET` et `POST /rh/annualisations/{id}/regularisation`. Gestes de journal `annualisation_declaree`, `annualisation_annulee`, `regularisation_calculee`. +2 tables avec RLS, registre +2, aucune action nouvelle.
- **Hypothèses À CONFIRMER par l'expert paie** : durée annuelle de 1 607 h ; heures excédentaires toutes payées à la même majoration (pas de coupure par semaine ni par seuil) ; taux horaire = salaire de base sur heures du contrat ; manque d'heures jamais retenu automatiquement ; aucun contrôle des durées hebdomadaires maximales ni des plafonds de variation.
- **Non fait** : suivi mensuel des heures réellement faites (les heures effectuées sont saisies en fin de période), absences pendant la période (la retenue continue de suivre RH13a), régularisation en cas de départ en cours de période, application automatique au bulletin.

## Maintien conventionnel EPNL (RH13d, migration 3072)

- La règle d'une nature d'absence peut choisir le maintien « conventionnel » (en plus de « aucun » et « légal »). Même formule que le légal (deux taux, carence, ancienneté minimale, durée de base, majoration par tranche de 5 ans, plafond), lue aux paramètres `ccn_maintien_*` du référentiel.
- **Aucune valeur n'est déposée** : le texte de la convention (IDCC 3218) n'est pas librement consultable (versions consolidées payantes) ; je n'invente aucun chiffre. Tant que les sept valeurs ne sont pas saisies d'après le texte et validées par une autre personne (R-RH53), le calcul d'un mois d'arrêt concerné se bloque avec le motif.
- Un mois mêlant des natures à maintien légal et conventionnel se bloque aussi.
- **À faire** : saisir et valider les valeurs conventionnelles (ancienneté, taux, durées, carence) ; vérifier si la convention prévoit des règles différentes pour accident du travail, maternité, ou par catégorie de personnel (non couvert).
