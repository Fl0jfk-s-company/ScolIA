# Socle 9 — lot X0 « correctifs immédiats » : livraison

- **Date :** 2026-12-06. **Conception :** `09_INTEROP.md` §24 point 1 et §25 (lot X0).
- **Statut :** codé, compilé (`cargo check -p ent-db`) et testé en unitaire (`cargo test -p domain-eleve`). **Non testé contre une base** : aucune base disponible dans la session ; le test d'intégration du reclassement reste à écrire avec le kit de tests à base (règle §23, pas de test silencieux sans base).

## Ce qui change

1. **Reclassement dans la transaction d'application** (`ent-db/src/imports.rs`). `classer_ligne` ne prend plus sa propre connexion : elle lit dans la transaction de l'appelant (prévisualisation, application, traitement d'un rejet). Avant, lors de l'application, une ligne créée plus haut dans le même lot était invisible pour les lignes suivantes (connexion séparée) : deux lignes identiques corrigées pouvaient créer deux élèves. Le comportement fonctionnel (rejet, existant, à créer ; jamais d'écrasement) est inchangé.
2. **Exports CSV « de travail (non officiel) »** (`domain-eleve` : LSU, LSL, Notanet, ONDE, Parcoursup). En-têtes de module explicites ; constante `MENTION_EXPORT_TRAVAIL` pour les écrans et noms de fichier ; **échappement unique** `csv_travail::cellule_csv` (guillemets, séparateur, retours à la ligne et neutralisation des formules `= + - @ tab CR`). Avant, trois exports (Notanet, ONDE, Parcoursup) ne neutralisaient pas les formules.
3. **XML du livret de référence non trompeur.** L'espace de noms `urn:fr:edu:scolarite:lsun:bilans:import` (d'allure ministérielle) devient `urn:scolia:export-de-travail:livret-periode`, avec l'attribut `officiel="non"`. Fichier de référence régénéré.

## Reste pour le socle 9 (hors X0)

- Écrire par les commandes du socle 2 et les ports du socle 4 plutôt que par `INSERT` direct dans `ent_eleve` / `ent_eleve_lien` : lot X2 (le moteur remplace le chemin de 144).
- Retrait côté écrans de tout libellé « export LSU / Parcoursup… » sans la mention de travail : à faire avec les écrans des socles 22, 23, 37, 38, 50 ; aucun bouton web ne propose aujourd'hui ces CSV (grep des crates `web`).
- Mécanisme des secrets de fédération et de canaux : décidé au lot X8 avec le socle 1.
