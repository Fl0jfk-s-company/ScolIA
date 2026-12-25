# Socle 50, lot E50-1 : appel par demi-journée (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §5. **Migration :** 3001 (plage 3000–3019 ; 3002 reste libre). `MIGRATION_TAG` inchangé. Dépend d'E50-0.

## Ce qui change
| Élément | Livré |
|---|---|
| `3001_ecole_e1_appel` | `ent_ecole_appel` (une séance par classe, jour et demi-journée, clôture), `ent_ecole_appel_ligne` (présent, absent, retard avec heure ; motif **codé**, jamais libre ; clés composites vers la classe et l'élève), `ent_ecole_appel_journal` (ouverture, clôture, réouverture avec motif codé, **ajout seul**, TRUNCATE refusé). Gardes : une séance ne se supprime pas et seule sa clôture change ; les lignes d'un appel clôturé ne changent pas ni ne se suppriment (exception : repointage de `eleve_id` par une fusion de fiches). RLS sur les 3 tables. |
| `domain-eleve::ecole_appel` | Demi-journée, statut, motifs codés, motif légitime (R131-5), période de comptage (mois civil ou 30 jours glissants), comptage des demi-journées d'absence sans motif légitime (une demi-journée comptée une fois), cohérence d'une ligne. 3 tests. |
| `ent-db::ecole_e1` | `ecole_appel_ouvrir` (idempotent ; jour à venir et jour non travaillé refusés, classe d'une école seulement), `ecole_appel_saisir` (élèves attendus = affectations en cours ; correction libre avant clôture), `ecole_appel_cloturer` (toutes les lignes présentes), `ecole_appel_rouvrir` (droit `appel.corriger`, motif codé), `ecole_appel_lire`, `ecole_absences_compter` (appels clôturés seulement, seuil et mode de l'école, `seuil_atteint`). |
| API | `POST /ecoles/appels`, `GET /ecoles/appels/{id}`, `POST …/lignes`, `…/cloturer`, `…/rouvrir`, `GET /eleves/{id}/ecole/absences?jour=`. |

## Choix par défaut, à relire
1. **Droits** : faire l'appel = `appel.faire_tout` (direction, vie scolaire, secrétariat, administrateur) ; un professeur n'a la main que sur ses classes, par la portée « ma classe » d'E50-5. Lecture : `appel.faire_tout`, `appel.corriger` ou `assiduite.suivre`.
2. **Comptage** : `autre` et `inconnu` ne sont pas des motifs légitimes tant que la direction ne les a pas requalifiés (la requalification est un lot suivant) ; seuil de signalement lu à l'école, 4 par défaut.
3. Pas d'alerte automatique ni de courrier à ce lot : le compteur est lu, la décision de signalement reste humaine.

## Reste du lot E50-1 (non fait ici)
Alerte d'appel oublié à l'heure limite, appel à la place d'un enseignant absent tracé comme tel, déclaration d'absence préalable par la famille, vue de lecture vers le registre d'assiduité du socle 15, départ en cours de demi-journée (socle 14).

## Vérification
- SQL : 3001 appliquée sur la base locale après les 528 migrations, rejouable sans erreur.
- `cargo test -p domain-eleve ecole` : 6 réussis. `cargo check` d'`ent-db` (tests, feature `labo`) et d'`ent-api` : verts.
- `tests_ecole_e1` (2 scénarios sur base) : écrits et compilés, **non joués ici** (binaire de test d'`ent-db` tué par manque de mémoire) ; à jouer par la CI.

## Compteurs
Tables avec RLS **+3** (`tests_rls.rs`), registre des données **+3**, registre de fusion **+1** (`ent_ecole_appel_ligne`) et rubrique de catégorie, liste de `migrate.rs` **+1**, `Action::TOUTES` inchangé, routes +6.
