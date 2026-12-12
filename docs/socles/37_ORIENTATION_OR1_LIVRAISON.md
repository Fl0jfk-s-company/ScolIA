# Socle 37 (orientation), lot OR1 : livraison

Conception : `docs/socles/37_ORIENTATION.md` (branche `claude/project-thread-ojvbza`), §10.1, §19.1, §23, §24.1, §25.3. Migrations 2740 et 2741.

## Ce que le lot fournit
| Brique | Contenu | Où |
|---|---|---|
| Paramètres de l'année | demi-journées prévues (préréglage 4, S37-01), dates de contrôle des sans-solution (S37-04), **mode « doublon »** (ORI-399, R-OR32) : préréglage « doublon », passage en « réel » par la direction avec confirmation | `ori_parametre_annee`, `GET/PUT /orientation/annees/{a}/parametres`, `POST …/mode` |
| Calendrier daté | 18 dates (Affelnet, Parcoursup, fiche Avenir, rencontres), **chacune sourcée** et marquée « à vérifier » ; ordre contrôlé (début ≤ fin, résultats après la saisie des familles, limite de la fiche avant sa consultation) ; reprise de l'année précédente décalée d'un an, toujours « à vérifier » ; événement `orientation.calendrier_maj` dans la transaction | `ori_calendrier_date`, `…/calendrier` |
| Types d'activités | dix préréglages (S37-02), création, archivage et restauration, jamais de suppression (déclencheur) | `ori_type_activite`, `/orientation/types-activite` |
| Référentiel de la fiche Avenir | champs (code, libellé, longueur) et échelle de l'avis du chef (rang, relecture un à un, R-OR18) ; quatre champs proposés **à vérifier** ; reprise de l'année précédente ; rien en dur | `ori_fiche_avenir_champ`, `ori_avis_chef_valeur`, `…/fiche-avenir/*` |
| Catalogue des formations cibles | ajout libre, UAI contrôlé, recherche (joker neutralisé), verrou de version, doublon actif refusé, archivage (ORI-111) | `ori_formation_cible`, `/orientation/formations` |
| Écran Leptos | `/web/orientation` : calendrier, paramètres, types, fiche Avenir, formations ; entrée de menu selon le moteur de droits | `web/crates/ent-web-app/src/modules/orientation/` |

## Droits
`orientation.plan_gerer` (direction, administrateur) : paramètres, types d'activités, mode. `orientation.catalogue_gerer` (secrétariat, direction, administrateur) : catalogue. Le **calendrier** et le **référentiel de la fiche Avenir** se gèrent avec l'un **ou** l'autre (ORI-105 et ORI-108 donnent la main au secrétariat). Toute lecture exige l'un des deux. Le professeur, la famille, l'élève, la comptabilité : refusés (testé).

## Écarts et limites
- **Liaison formation ↔ destination du 23** (critère de fin du lot) : `orn_destination` n'existe pas dans ENT (lot B8 du socle 23). La colonne n'est pas créée ; elle arrive avec OR5, qui posera la clé étrangère.
- **Référent orientation par mission** (socle 6, mission 355) : non branché ; les droits se donnent par rôle ou par attribution manuelle de l'action.
- **Import BCN et annuaire** (socle 9, X4) : non fait ; `origine` vaut `saisie`.
- Les quatre champs proposés pour la fiche Avenir portent une longueur de 1000 caractères **à confirmer** avec le texte de l'année (RG-O13 [NV]) : ils restent « à vérifier » jusqu'à relecture.
- Aucun mobile à ce lot (le mobile du socle 37 arrive avec OR2 et OR11 : pointage, calendrier de l'élève).
- Aucune notification et aucun envoi : le mode « doublon » est la valeur par défaut ; les lots suivants liront `mode_campagne`.

## Vérifications
Tests unitaires (calendrier, codes, UAI, présentation web) ; tests `ent-db` sur PostgreSQL local (`tests_orientation_or1.rs` : droits, version, mode, calendrier, types, référentiel, catalogue, suppression refusée par la base).
