# Socle 50, lot E50-5 : équipe d'une classe et portée « ma classe » (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §3 (E50-5). **Migration :** 3007 (plage 3000–3019). `MIGRATION_TAG` inchangé. Dépend d'E50-0 à E50-3.

## Ce qui change
| Élément | Livré |
|---|---|
| `3007_ecole_e5_equipe` | `ent_ecole_classe_equipe` : titulaire, remplaçant, décloisonné, décharge, ATSEM, avec dates ; une ligne ne se supprime pas (annulation tracée, seules la fin et l'annulation changent). RLS. Ne touche pas aux missions du socle 6. |
| `ent-db::ecole_e5` | Affecter (un seul titulaire à la fois par classe, classe d'une école seulement), annuler, lister ; **portée « ma classe »** : un professeur n'agit que sur les classes où il est titulaire, remplaçant, décloisonné ou en décharge **à la date du jour concerné** ; direction, vie scolaire et secrétariat gardent leurs droits d'établissement. |
| Branchement | Appel (ouvrir, saisir, clôturer), cahier journal (écrire, lire) et livret (positionner, apprécier, lire) passent par la portée. Les professeurs peuvent désormais faire l'appel, tenir le cahier journal et le livret **de leurs classes**. Lecture du livret : plus d'accès d'établissement pour un professeur. |
| API | `GET/POST /ecoles/classes/{classe}/equipe`, `POST /ecoles/equipe/{id}/annuler`. |

## Choix par défaut, à relire
1. Seule la gestion du référentiel affecte une équipe ; une direction d'école dédiée (mission de directeur au socle 6) viendra avec le socle 6.
2. L'ATSEM figure à l'équipe mais n'a aucun droit d'appel ni d'écriture à ce lot (liste de classe sans dossier : lot suivant).
3. Signature de `ecole_cahier_journal_lire` et `ecole_livret_lire` : un `user_id` en plus.

## Vérification
3007 appliquée sur la base locale ; `cargo check` d'`ent-db` (tests, `labo`) et d'`ent-api` verts. Scénario `tests_ecole_e5` écrit et compilé, **non joué ici** (mémoire du conteneur) : à jouer par la CI, avec les scénarios d'E50-1 à E50-3 que la portée modifie.

## Compteurs
Tables avec RLS **+1**, registre des données **+1**, liste de `migrate.rs` **+1**, `Action::TOUTES` inchangé, routes +3.
