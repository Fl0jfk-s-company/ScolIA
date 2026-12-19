# Socle 50, lot E50-7 : écrans web (première tranche : « Écoles »)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-283523`. **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §3 (E50-7). Aucune migration. Dépend d'E50-0.

## Ce qui change
| Élément | Livré |
|---|---|
| `ent-types::ecole` | Contrat partagé de `GET /ecoles` : `EcoleProfilDto`, `JoursEcoleDto` (mêmes champs que la réponse d'`ent-api`). |
| `ent-web-api::ecole` | Client `ApiClient::ecoles()`. |
| `ent-web-app::modules::ecole` | Écran **Écoles** (`/web/ecoles`) : type, UAI, jours de classe, seuil de signalement (mois civil ou glissant), direction désignée ou à désigner ; états chargement, erreur avec relance, vide. Présentation pure testée (`modele.rs`). Entrée de menu « Écoles » pour qui gère le référentiel, à côté de « Référentiel ». |

Le serveur reste seul juge des droits : l'écran n'ajoute aucune règle.

## Reste du lot E50-7
Écrans de l'appel du matin (enseignant), du cahier journal, du livret par période, de l'équipe de classe, de l'export ONDE et de la liste communale ; édition du profil d'école. Chaque écran se branche sur les routes `/ecoles/*` déjà livrées.

## Vérification
`cargo test -p ent-web-app --lib` : 739 réussis (dont la présentation des écoles et les listes de navigation inchangées) ; `cargo clippy -p ent-web-app -p ent-web-api --lib --tests -D warnings` : propre ; `cargo fmt --check` des crates bloquantes (web et `ent-types`) : propre. Le build wasm et les tests contre le backend relèvent de la CI.

## Complément (2026-12-19) : écran « Appel de l'école »
- Reprise de la PR 327 sur ENT (fusion sans conflit ; registre de fusion des élèves remis en ordre alphabétique, test `registre_sans_doublon_et_trie` de nouveau vert).
- Écran `/web/appel-ecole` (menu « Appel de l'école », pour qui a des classes) : classe, demi-journée (matin avant 12 h, sinon après-midi), pointage présent / absent (motif codé) / en retard (heure), « Tous présents », « Enregistrer », « Appel fait » (enregistre puis clôture), « Rouvrir pour corriger » (motif obligatoire) sur un appel clôturé. Le serveur reste seul juge des droits, des élèves attendus et de la clôture.
- `ent-types::ecole` : `AppelEcoleDto`, `LigneAppelEcoleDto`, `LigneAppelEcoleSaisieDto` ; client `ApiClient::{ouvrir,saisir,cloturer,rouvrir}_appel_ecole`.
- Vérifié en local : `cargo test -p domain-eleve` (507), `cargo clippy -D warnings` (domain-eleve, ent-db, ent-api, ent-web-app, ent-web-api), `cargo test -p ent-web-app --lib` (1269), fmt web et ent-types propres.
- Non vérifié en local (mémoire) : tests d'intégration d'`ent-db` (CI), build wasm (CI).
- **Reste du lot E50-7** : cahier journal, livret par période, équipe de classe, export ONDE et liste communale (routes déjà livrées).
