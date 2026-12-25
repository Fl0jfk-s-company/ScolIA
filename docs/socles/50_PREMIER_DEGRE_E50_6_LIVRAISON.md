# Socle 50, lot E50-6 : relation avec la commune (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §2 (principe 6) et §3 (E50-6). **Migration :** 3008 (plage 3000–3019). `MIGRATION_TAG` inchangé. Dépend d'E50-0.

## Ce qui change
| Élément | Livré |
|---|---|
| `3008_ecole_e6_commune` | `ent_ecole_commune_convention` (une par école : libellé, date de naissance et régime de restauration en option, active ou non) ; `ent_ecole_commune_liste` : journal des listes remises, **ajout seul**, sans fichier ni identité. RLS. |
| `domain-eleve::ecole_commune` | Rendu CSV `scolia-commune-1` : nom, prénom, classe, niveaux toujours ; date de naissance et régime **seulement** si la convention les prévoit. 1 test. |
| `ent-db::ecole_e6` | Poser et lire la convention (`referentiel.gerer` / `.lire`), exporter la liste des élèves de l'école à une date (`exports.officiels`) : refusée sans convention ou si elle est inactive. Jamais d'allergie, d'absence ni de texte libre. |
| API | `GET/PUT /ecoles/commune/{site}/convention`, `GET /ecoles/commune/{site}/liste?jour=`. |

## Choix par défaut, à relire
1. Export à la demande du directeur (Q-50-3), sans abonnement automatique de la commune.
2. Le régime est le champ `regime` de l'élève (demi-pensionnaire, externe…) ; le lien fin avec les droits au repas du socle 40 et le périscolaire du socle 43 reste à faire.

## Vérification
3008 appliquée sur la base locale ; `cargo test -p domain-eleve ecole` : 12 réussis ; `cargo check` d'`ent-db` (tests, `labo`) et d'`ent-api` verts. Scénario `tests_ecole_e6` écrit et compilé, **non joué ici** (mémoire du conteneur) : à jouer par la CI.

## Compteurs
Tables avec RLS **+2**, registre des données **+2**, liste de `migrate.rs` **+1**, `Action::TOUTES` inchangé, routes +3.
