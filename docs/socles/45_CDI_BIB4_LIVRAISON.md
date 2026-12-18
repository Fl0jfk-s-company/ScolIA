# Socle 45 (CDI), lot BIB4 : séries de classe et prêt à l'internat — livraison

Statut : **implémenté** (serveur : migration, métier, API, tests labo écrits ; CI à confirmer). Web et mobile : non faits dans ce lot.
Source de conception : `docs/socles/45_CDI.md` §10.2, CDI-157 à CDI-160, CCD-18, R-CDI22.

## Ce qui est livré
- **CDI-157 Prêter une série** (`POST /cdi/series-classe`, droit `cdi.preter`) : 1 à 200 exemplaires d'une même notice, tous disponibles, prêtés au professeur titulaire de la carte (catégorie `personnel`). Un prêt par exemplaire, origine `serie`, rattaché à la série. Le maximum personnel ne s'applique pas (les prêts de série sont exclus du décompte) ; un retard du professeur bloque, avec dérogation motivée. Tout ou rien : un refus ne laisse aucun exemplaire sorti.
- **CDI-158 Attribuer** (`POST /cdi/series-classe/{id}/attributions`) : un exemplaire encore prêté dans la série est attribué à un élève ; réattribuer remplace l'attribution. Un professeur n'attribue qu'aux élèves qu'il peut suivre (D-022, `eleves_autorises`) et ne voit que **ses** séries (R-CDI22) ; le comptoir voit et attribue pour toutes.
- **CDI-159 Rendre et voir les manquants** (`GET /cdi/series-classe/{id}/bilan`) : le retour se fait au scan, exemplaire par exemplaire (même route que le comptoir) ; il met fin à l'attribution (l'élève est détaché dans la transaction) et clôt la série avec son dernier exemplaire. Le bilan liste les manquants et l'élève attributaire s'il y en a un ; sans attribution, le manquant reste rattaché au professeur (CCD-18) qui peut le réattribuer. `GET /cdi/series-classe` : liste des séries de l'acteur.
- **CDI-160 Prêt à l'internat** (`POST /cdi/prets/internat`, droit `cdi.preter`) : mêmes contrôles que le comptoir, réservé aux cartes de la catégorie `eleve_interne`, origine `internat`. L'habilitation du surveillant est son droit de prêter (modèle « Comptoir CDI »).

## Données
Migration **2914** (voir `MIGRATIONS.md`) ; registre : `ent_pret_serie`, `ent_pret_serie_attribution` (données personnelles). RLS posée ; gardes en base.

## Limites connues et suite
- Pas de sélection des élèves par classe/cours dans l'API (le professeur attribue élève par élève ; l'attribution en lot par classe viendra avec l'écran web).
- La distribution « attribution en lot par le professeur principal » des manuels relève de BIB8.
- Pas d'écran web ni mobile dans ce lot.
- Les scénarios Postgres (`tests_cdi_bib4.rs`) ne tournent qu'en CI (feature `labo`).
