# Socle 50, lot E50-3 : livret scolaire du premier degré (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §3 (E50-3). **Migration :** 3004 (plage 3000–3019 ; 3002 et 3005 libres). `MIGRATION_TAG` inchangé. Dépend d'E50-0.

## Ce qui change
| Élément | Livré |
|---|---|
| `3004_ecole_e3_livret` | `ent_ecole_livret_position` (élève, année, période T1-T3 ou S1-S2, domaine, quatre niveaux de maîtrise : non atteints, partiellement atteints, atteints, dépassés) et `ent_ecole_livret_periode` (appréciation de 600 caractères au plus, visa du directeur). Une période visée est figée (positions et appréciation) ; un bilan ne se supprime pas ; seule la réouverture remet le visa à vide. Exception : repointage de `eleve_id` par une fusion de fiches. RLS sur les 2 tables. |
| `domain-eleve::ecole_livret` | Périodes, maîtrises, domaines par cycle (cycle 1 : langage, EPS, arts, mathématiques, explorer le monde ; cycles 2 et 3 : neuf disciplines), cycle déduit du niveau de la classe, validité de l'appréciation. 1 test. |
| `ent-db::ecole_e3` | Positionner (le dernier gagne ; domaine hors cycle refusé ; classe à plusieurs niveaux : domaines de l'ensemble), apprécier, lire (avec les domaines attendus), viser (tous les domaines attendus positionnés et appréciation rédigée), rouvrir. |
| API | `GET /ecoles/livret/{annee}/{eleve}/{periode}`, `PUT …/positions`, `PUT …/appreciation`, `POST …/viser`, `POST …/rouvrir`. |

## Choix par défaut, à relire
1. **Droits** : positionner et rédiger = `competences.evaluer` ; lire = `competences.lire` ; viser et rouvrir = `cahier.viser` (direction). Pas encore de portée « mes élèves » ni de lecture par la famille.
2. Les quatre niveaux de maîtrise servent aussi au cycle 1 (le carnet de suivi des apprentissages de maternelle, sans niveaux chiffrés, est un lot suivant).
3. Hors lot : bilan de fin de cycle, remise à la famille, rendu PDF (socle 7), export LSU.

## Vérification
3004 appliquée sur la base locale ; `cargo test -p domain-eleve ecole` : 8 réussis ; `cargo check` d'`ent-db` (tests, `labo`) et d'`ent-api` verts. Scénario `tests_ecole_e3` écrit et compilé, **non joué ici** (mémoire du conteneur) : à jouer par la CI.

## Compteurs
Tables avec RLS **+2**, registre des données **+2**, registre de fusion **+2** (+ catégorie), liste de `migrate.rs` **+1**, `Action::TOUTES` inchangé, routes +5.
