# Socle 50, lot E50-4 : export ONDE (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §3 (E50-4). **Migration :** 3006 (plage 3000–3019 ; 3002, 3005 libres). `MIGRATION_TAG` inchangé. Dépend d'E50-0.

## Ce qui change
| Élément | Livré |
|---|---|
| `3006_ecole_e4_onde` | `ent_ecole_onde_export` : journal **en ajout seul** (qui, quand, site, nature, période, nombre de lignes et d'anomalies) ; ni fichier ni identité conservés. RLS. |
| `domain-eleve::ecole_onde` | Rendu CSV `;` versionné (`scolia-onde-1`, en-tête `ine;nom;prenom;date_naissance;sexe;classe;niveaux;cycle`), neutralisation de l'injection de formule des tableurs, contrôles de cohérence (INE absent ou invalide, date de naissance, sexe, niveau de classe absents). 3 tests. |
| `ent-db::ecole_e4` | `ecole_onde_exporter` : **effectifs** à une date (affectation en cours dans une classe de l'école), **admissions** (première affectation à l'école dans la période), **radiations** (dernière affectation terminée dans la période, sans suite à l'école). Identité (date de naissance, sexe) lue à la version courante de l'identité de l'élève à la date. Les anomalies sont listées, jamais exclues du fichier. Droit `exports.officiels`. Période d'un an au plus. |
| API | `GET /ecoles/onde/{site}/{nature}?du&au` (natures : effectifs, admissions, radiations). |

## Choix par défaut, à relire
1. La spécification d'import ONDE n'est pas publique [H] : l'export est un tableur versionné (09_INTEROP FX-04 « tableur en attendant »), sans dépôt automatique.
2. L'ancien stub `onde_export.rs` reste en place (inchangé) ; il sera retiré quand plus rien ne l'appelle.
3. Pas de filtre par mesure de protection d'adresse : l'export ne contient pas d'adresse.

## Vérification
3006 appliquée sur la base locale ; les trois requêtes de sélection exécutées à la main sur des données de test (effectifs : 2, admissions : 2, radiations : 0 pour la période choisie) ; `cargo test -p domain-eleve ecole` : 11 réussis ; `cargo check` d'`ent-db` (tests, `labo`) et d'`ent-api` verts. Scénario `tests_ecole_e4` écrit et compilé, **non joué ici** (mémoire du conteneur) : à jouer par la CI.

## Compteurs
Tables avec RLS **+1**, registre des données **+1**, liste de `migrate.rs` **+1**, `Action::TOUTES` inchangé, routes +1.
