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

## Complément 2 (2026-12-19) : cahier journal, livret, ONDE et liste communale (web)
- `/web/cahier-journal` : classe et jour, entrées par demi-journée et domaine, enregistrement, visa et réouverture.
- `/web/livret-ecole` : élève et période (T1 à T3, S1, S2), maîtrise par domaine attendu (cycle déduit par le serveur), appréciation, visa et réouverture.
- `/web/ecole-commune` (menu « ONDE et commune », gestionnaires du référentiel) : contrôle d'un export ONDE (effectifs, admissions, radiations) avec anomalies, et liste communale ; le tableur s'affiche en lecture seule.
- Types partagés `ent-types::ecole` et client `ApiClient` correspondants ; routes ajoutées au groupe de fin de `lib.rs` (limite de 16 enfants du macro `view!`).
- **Pas faits** : écran d'équipe de classe (E50-5, il faut un sélecteur de personnel), téléchargement du CSV en fichier, mobile (Android et iOS : non compilables dans cet environnement, donc non livrés pour ne pas pousser du code non vérifié).

## Corrections après contre-revue (2026-12-22)

- **Livret** : le professeur affecté à la classe lit, positionne et apprécie (avant : refus 403, contrairement à ce
  qu'annonçait E50-5). Viser et rouvrir restent à la direction.
- **Classe à deux cycles** (GS-CP) : le visa demande tous les domaines d'un des deux cycles, le niveau de l'élève
  n'étant pas enregistré.
- **Réouverture d'un appel** : motif choisi dans la liste du serveur, bouton réservé à `appel.corriger`.
- **ONDE** : date de début obligatoire pour les admissions et les radiations.
- **Cahier journal** : « Retirer » enlève bien l'entrée visée.
- **Mise en route depuis l'interface** : profil d'école et niveaux des classes sur l'écran « Écoles », écran « Équipe
  de classe », menus de l'école ouverts à la direction.

Restent ouverts (mineurs) : l'appel est accepté un jour férié ou de vacances ; l'appartenance à l'établissement de la
personne affectée ou désignée n'est pas vérifiée ; les menus de l'école sont montrés à tous les professeurs.

À la relecture : l'instituteur affecté seulement par « Équipe de classe » (sans service d'enseignement) voit sa classe
dans « mes classes » et le nom de ses élèves ; l'ATSEM non. Les champs sensibles restent masqués par le profil.
