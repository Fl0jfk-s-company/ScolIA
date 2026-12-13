# Socle 51, lot PBA2 (unités post-bac) : livraison

**Date :** 2026-12-10. **Branche :** `claude/project-thread-v4r7gl`. **Migration :** **3022**, en fin de `MIGRATIONS` (règle 38). **Droit :** `postbac.unites` (aucun rôle par défaut, établissement seulement). Serveur seulement, pas prêt pilote.
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §6, §20.1, §25 ; R-PBA1 ; PBA-100, 101, 106, 107, 108.

## Livré
* `cfa_declarer`, `cfa_lister` : CFA partenaires (SIRET à clé de Luhn, unique par établissement ; UAI normalisé en majuscules).
* `unite_creer` (PBA-100) : section de BTS, CPGE, UFA (M1, CFA partenaire obligatoire) ou CFA (M2, numéro de déclaration d'activité de 11 chiffres). Le modèle est porté par l'unité ; règles doublées par des contraintes de base. `unite_cfa_partenaire` (PBA-101, avec la référence de la convention), `unite_fermer`, `unite_lister`. Journal des unités en ajout seul.
* `postbac_sous_public_rattacher`, `_retirer`, `postbac_sous_publics` (PBA-106) : un groupe n'appartient qu'à une unité, avec sa nature (apprentis, scolaires, mixte).
* `postbac_periodisation_choisir`, `postbac_periodisation` (PBA-107) : semestres ou trimestres par unité et par année.
* `postbac_effectifs` (PBA-108) : élèves affectés aux groupes d'une unité un jour donné, par statut daté (PBA1) ; sans statut daté, compté « scolaire ».
* Le contrat d'apprentissage (PBA7) peut citer son unité (colonne `unite_id`, nullable).

## Hors du lot
Le socle 50 (EC1) n'est pas versé : l'unité est portée par une table propre que EC1 pourra référencer. Création des semestres comme périodes d'évaluation, colloscope (PBA4), routes et écrans, événements. Compte RLS : +5.
