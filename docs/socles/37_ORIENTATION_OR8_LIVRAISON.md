# Socle 37, lot OR8 : admission, élèves sans solution, réorientation — livraison

Conception : `37_ORIENTATION.md` §12 à 14 ; ORI-257, 258, 262, 300 à 303, 320 à 322, R-OR26.

## Ce qui est fait
**Migration 2750** : 4 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Admission** (ORI-257, 258, 262) : l'**élève seul** déclare sa situation (accepté, en attente, sans proposition, démission) et coche « vœux confirmés » (date du jour par défaut) ; une ligne par élève et année, jamais supprimée. La direction et les gestionnaires voient toutes les déclarations (les « sans proposition » en tête) ; le professeur principal, celles de ses classes ; la famille d'un mineur et l'équipe lisent la situation d'un élève.
- **Élèves sans solution** (ORI-300 à 303, R-OR26) : le calcul, réservé aux gestionnaires, n'est possible qu'à partir de la **date de contrôle paramétrée** ; il ouvre un suivi pour chaque élève ayant des vœux d'affectation sans inscription confirmée (origine `affelnet`) ou déclaré « sans proposition » (origine `parcoursup`). Rejouable, jamais de doublon, un suivi clos n'est jamais rouvert. La direction désigne un **responsable** ; celui-ci ou un gestionnaire consigne des **actions datées en ajout seul** (appel, rendez-vous, commission, CIO) et **clôt avec un motif codé** (précision obligatoire pour « injoignable signalé » et « autre solution »).
- **Réorientation** (ORI-320 à 322) : demandée par l'élève, la famille d'un mineur ou un personnel habilité ; **une seule demande en cours** par élève et par année ; **instruite** par l'équipe (avis interne, jamais montré à l'élève ni à la famille) ; **décidée par la direction** (procédure ouverte, refus motivé, abandon) ; le demandeur peut retirer sa demande tant qu'elle n'est pas décidée.
- Événements `orientation.admission_etat`, `.sans_solution_calcule`, `.suivi_clos`, `.reorientation_demandee`, `.reorientation_decidee` (identifiants seulement).

**Routes** : 13 sous `/orientation/admission…`, `/orientation/sans-solution/calcul`, `/orientation/suivis…`, `/orientation/reorientations…`.

## Choix par défaut (D-069)
1. **Procédure de changement d'orientation** (commission, notification à la famille) : portée par le socle 23 ; ce lot ne fait que **tracer la demande et la décision** (« procédure ouverte »).
2. Pas de notification automatique aux responsables de suivi (socle 19 absent) ; ils retrouvent leurs suivis dans la liste.
3. Les élèves sans solution Affelnet se déduisent des vœux et résultats saisis (OR5) : sans saisie, pas de suivi.
