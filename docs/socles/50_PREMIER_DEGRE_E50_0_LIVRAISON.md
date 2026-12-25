# Socle 50, lot E50-0 : profil d'école et niveaux d'une classe (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §4. **Migration :** 3000 (plage 3000–3019). `MIGRATION_TAG` inchangé.

## Ce qui change
| Élément | Livré |
|---|---|
| `3000_ecole_e0_profil` | `ent_ecole_profil` (une ligne par site : type maternelle / élémentaire / primaire, UAI de l'école, directeur, jours de classe, seuil de signalement 4 par défaut, mois civil ou glissant) ; `ent_ecole_classe_niveau` (0..3 niveaux par classe, clés composites, déclencheur : quatrième niveau refusé, site de la classe sans profil d'école refusé). RLS posée sur les deux tables. |
| `domain-eleve::ecole` | Règles pures : rang et cycle d'un niveau (PS à CM2), format d'UAI, compatibilité niveau / type d'école, validation de l'ensemble des niveaux d'une classe. 3 tests. |
| `ent-db::ecole_e0` | `ecole_profil_poser_for_actor`, `ecoles_lister`, `classe_niveaux_poser_for_actor` (remplace l'ensemble), `classe_niveaux_lister`. Lecture : `referentiel.lire` ; écriture : `referentiel.gerer`. Le type d'école ne peut pas changer au détriment des niveaux déjà posés (409). |
| API | `GET/POST /ecoles`, `GET/PUT /classes/{classe}/niveaux-ecole`. |

## Choix par défaut, à relire
1. **Droits** : pas de nouvelle action `ecole.diriger` à ce lot (elle toucherait la matrice des rôles, qui évolue dans d'autres branches) ; les droits du référentiel servent. L'action propre arrive avec la mission de directeur au socle 6 (E50-5).
2. Trois niveaux au plus par classe, seuil de signalement de 4 demi-journées, mois civil (Q-50-2).

## Vérification
- SQL : les 528 migrations de `migrate.rs` appliquées dans l'ordre sur une base locale vierge sans erreur ; 3000 vérifiée à la main (doublon de site, UAI et type refusés, quatrième niveau refusé, RLS activée et forcée).
- `cargo test -p domain-eleve ecole` : 3 réussis. `cargo check` d'`ent-db` (tests et feature `labo` compris) et d'`ent-api` : verts.
- `tests_ecole_e0` (2 scénarios sur base) : écrits et compilés, **non joués ici** (l'édition de liens du binaire de test d'`ent-db` est tuée par manque de mémoire dans ce conteneur) ; à jouer par la CI.

## Compteurs
Tables avec RLS **+2** (`tests_rls.rs`), registre des données **+2** (domaine `emploi_du_temps_structure`), liste de `migrate.rs` **+1** (fin de tableau), `Action::TOUTES` inchangé, routes +4.
