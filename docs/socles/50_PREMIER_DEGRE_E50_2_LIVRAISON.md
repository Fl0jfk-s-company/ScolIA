# Socle 50, lot E50-2 : cahier journal (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §3 (E50-2). **Migration :** 3003 (plage 3000–3019 ; 3002 libre). `MIGRATION_TAG` inchangé. Dépend d'E50-0.

## Ce qui change
| Élément | Livré |
|---|---|
| `3003_ecole_e2_cahier_journal` | `ent_ecole_cahier_journal` (une page par classe et par jour, visa du directeur) et `ent_ecole_cahier_entree` (jusqu'à 40 entrées numérotées : demi-journée, domaine d'apprentissage codé, contenu 1 à 2000 caractères). **Aucun élève référencé** : le cahier décrit l'enseignement. Gardes : une page ne se supprime pas et seul son visa change ; une page visée est figée (entrées non ajoutées, modifiées ni supprimées). RLS sur les 2 tables. |
| `domain-eleve::ecole_cahier` | 13 domaines codés (langage, français, mathématiques, langues vivantes, EPS, arts, EMC, sciences, histoire-géographie, explorer le monde, numérique, vie de classe, autre), validation du contenu. 1 test. |
| `ent-db::ecole_e2` | Écrire la page (remplace toutes les entrées, crée la page au besoin, jusqu'à demain), lire, viser (page vide refusée), rouvrir. |
| API | `GET/PUT /ecoles/classes/{classe}/cahier-journal/{jour}`, `POST /ecoles/cahier-journal/{id}/viser`, `…/rouvrir`. |

## Choix par défaut, à relire
1. **Droits** : écrire = `cahier.ecrire`, lire = `cahier.lire`, viser et rouvrir = `cahier.viser`. `cahier.ecrire` et `cahier.viser` sont aujourd'hui détenus à l'échelle de l'établissement par la direction et l'administrateur seulement : le professeur des écoles écrit et lit le cahier journal de ses classes par la portée « ma classe » (E50-5).
2. Réouverture non journalisée à ce lot (le visa porte l'auteur et l'instant ; un journal de réouverture viendra si l'inspection l'exige).
3. Reprise de la semaine précédente et vue de l'inspection : lots suivants.

## Vérification
3003 appliquée sur la base locale ; `cargo test -p domain-eleve ecole` : 7 réussis ; `cargo check` d'`ent-db` (tests, `labo`) et d'`ent-api` verts. Scénario `tests_ecole_e2` écrit et compilé, **non joué ici** (mémoire du conteneur) : à jouer par la CI.

## Compteurs
Tables avec RLS **+2**, registre des données **+2**, liste de `migrate.rs` **+1**, `Action::TOUTES` inchangé, routes +4.
