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

## Écritures comptables en brouillard (RH19c, migration 3074)

- **Schéma des comptes** (`ent_paie_compte_schema`, `GET` et `PUT /paie/schema-comptable[/{role}]`, droit `comptabilite.parametrer`) : un compte par rôle. Valeurs par défaut du plan comptable général usuel, **À CONFIRMER par l'expert-comptable** : 641 rémunérations, 645 cotisations patronales, 647 prévoyance et santé (part patronale), 421 net à payer, 425 acomptes, 427 saisies, 431 URSSAF (CSG et CRDS comprises), 437 autres organismes (retraite, chômage, prévoyance), 4421 prélèvement à la source, et pour les congés payés 641200 et 645100 en charge, 428200 et 438200 en dette (numéros à 6 chiffres comme le plan de l'entité ; 4421, 4282 et 4382 sont écrits 442100, 428200 et 438200). Ces cinq comptes (442100, 428200, 438200, 641200, 645100) sont ajoutés au plan livré, libellés « À CONFIRMER », et, pour les entités déjà créées, par la migration 3075 (insertion des seuls comptes absents).
- **Écriture du journal** : débit des rémunérations (gains et non soumis, moins la reprise d'avantages en nature) et des cotisations patronales, crédit du net à payer, des acomptes, des saisies, du prélèvement à la source et des organismes (parts salariales et patronales, réductions déduites). Le classement des rubriques par organisme (URSSAF ou autres) est une hypothèse À CONFIRMER. Un écart d'équilibre est affiché et **bloque la transmission** : jamais d'écriture forcée.
- **Provision de congés payés** : écriture de la **variation** depuis la provision précédente du même employeur (reprise si elle baisse). Charge et dette de rémunération, charge et dette de cotisations.
- **Transmission** (`GET` et `POST /paie/calculs/{id}/ecritures`, `GET` et `POST /paie/provisions/{id}/ecritures`) : droit `paie.valider` côté paie, puis `comptabilite.saisir` côté comptabilité ; l'écriture naît **en brouillard** dans le journal des opérations diverses (pièce `PAIE-AAAA-MM-…`), **jamais validée** (la validation reste un geste du 48). Une seule transmission par objet (`ent_paie_ecriture_transmise`, ajout seul) ; refusée si déséquilibrée, si un compte manque au plan de l'entité ou si la période comptable est close. +2 tables avec RLS, registre +2, gestes `schema_comptable_defini`, `ecriture_paie_transmise`.
- **Une seule transaction** : brouillard, trace de transmission et geste de journal sont validés ensemble (verrou par objet) ; une panne ne laisse aucun brouillard orphelin et un rejeu ne transmet pas deux fois. Les comptes collectifs 421 et 425 exigent un tiers côté 48 : la paie utilise un tiers « personnel » agrégé par compte (créé au besoin, aucun nom). La validation de l'écriture par la comptabilité reste soumise à la double validation des comptes de personnel (421, 425, 427, 431, 437).
- **Limites** : pas de ventilation par section analytique : les axes du 48 sont des activités, sans nom de personne, et un coût par salarié est volontairement hors de leur portée (R-CG21, R-RH41) ; le journal « paie » dédié du 48 n'est pas utilisé (les opérations diverses l'interdisent) ; le rapprochement avec le paiement des nets (RH19a) attend la PR 485.
