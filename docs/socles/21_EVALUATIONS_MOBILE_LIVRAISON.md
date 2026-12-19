# Socle 21 — suivi des évaluations sur mobile : livraison (lots V10 et V11, lecture)

Deux modules (Android Kotlin/Compose et iOS SwiftUI), registre de modules, **sans route serveur neuve** : ils consomment
`ent-api/src/evaluations_v11.rs` et `evaluations_v10.rs`.

| Module | Visible pour | Ordre | Routes |
|---|---|---|---|
| `ALERTES_COURS` « Élèves en difficulté » | personnel qui enseigne (`enseigne`) | 330 | `GET /eva/enseignements`, `GET /eva/cours/{id}/periodes` (déjà en liste), `GET /eva/v11/cours/{id}/alertes?periode=` |
| `EVALUATIONS_NON_PUBLIEES` « Évaluations à publier » | personnel avec `periodes.verrouiller` à l'établissement (direction) | 331 | `GET /eva/v10/non-publiees` |

- **Alertes d'un cours** : le professeur choisit un de ses cours, la période (par défaut celle du jour, sinon la dernière
  commencée), et lit le nombre d'élèves sous le seuil, puis pour chacun la moyenne du cours et les **faits** écrits par le
  serveur. Les élèves sont rangés **par nom, jamais par moyenne** (R-V40, pas de classement) ; ceux sans alerte ne sont pas
  montrés. Le rappel du serveur (« ces alertes aident à repérer, elles ne décident de rien ») est affiché sous la liste.
- **Évaluations à publier** : la direction voit, de la plus ancienne à la plus récente, les évaluations non publiées au-delà
  du délai de l'établissement : titre, cours, date, ancienneté et état (résultats saisis, en cours de correction,
  publication programmée). La relance des professeurs et la publication restent sur le web.
- **Droits** : le client ne calcule ni moyenne ni seuil ; il ne fait que montrer. Le serveur reste juge (cours du professeur,
  droit de direction, journal des consultations R-V44). Un 403 ou un 404 donne un écran vide. Ni la famille ni l'élève ne
  voient ces modules, même avec des droits (testé). Rien n'est gardé hors ligne : ce sont des données d'élèves en difficulté.
- **Contrat** : `contrat/mobile/routes.d/suivi_evaluations.txt`, fixtures `contrat/mobile/suivi_evaluations/`, produites par les
  types Rust (`crates/ent-types/tests/contrat_mobile_suivi_evaluations.rs`) et décodées par le vrai client Kotlin et Swift
  (`ContratModule`).
- **Hors périmètre mobile (web)** : réglage des seuils (position souple, normale, stricte), alertes d'une classe pour le
  professeur principal, « ce qui a changé depuis le dernier conseil », suites humaines, statistiques de période, harmonisation,
  évaluations communes.

**Vérifié :** tests du noyau Kotlin (suite complète) et test de contrat Rust en local. **Non compilé ici :** écrans Compose et tout
le Swift (CI Android et Mac).
