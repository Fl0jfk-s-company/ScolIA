# Socle 9 : lot L34, imports et exports à l'écran (première part)

- **Date :** 2026-12-27.
- **Statut :** codé et essayé en local ; non validé sur de vraies plateformes ni avec de vrais fichiers.

## Livré
- `/web/imports/eleves` (droit `imports.appliquer`) : dépôt d'un CSV UTF-8, aperçu, lignes rejetées à écarter, validation, abandon d'un lot non validé, reprise d'un lot en attente, historique (lots X2c et X3, en partie).
- `/web/exports/officiels` (droit `exports.officiels`) : LSL, LSU, brevet, Parcoursup et ONDE **marqués « fichiers de travail, non homologués »**, contrôle des données manquantes avant export, registre des exports (migration 7650) (lot X7, en partie).
- Annuaire **OneRoster 1.1 CSV** (élèves présents, enseignants, classes ; aucun responsable, aucun élève protégé), expérimental (lot X17, en partie ; droits `exports.officiels` et `eleves.exporter`).

## Limites connues
- Un lot **validé** ne s'annule pas en bloc (compensation non écrite).
- OneRoster : un cours par classe (pas de répartition par matière), nom des enseignants déduit du nom affiché du compte ; ni SDS v2.1 ni Apple School Manager.

## Non fait dans ce lot
X2b (mémoire de la source et trois voies), X8 (bouton et réglage de connexion externe), X11 (ScolIA fournisseur d'identité), X15 (import ICS dans l'agenda), X18 (`pain.002`), X19 (matrice de conformité, plan de réversibilité).
