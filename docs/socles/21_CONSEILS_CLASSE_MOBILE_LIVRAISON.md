# Socle 21 — conseils de classe sur mobile : livraison (EVA-08, EVA-09, ORI-02, côté appli)

Module `CONSEILS_CLASSE` « Conseils de classe » (Android Kotlin/Compose et iOS SwiftUI), registre de modules, ordre d'affichage
262, **sans route serveur neuve** : il consomme les routes `/evaluations/conseils*` de `ent-api/src/evaluations.rs`. Visible du
**personnel qui a le droit `conseils.gerer`** (affichage seulement : le serveur reste seul juge de chaque appel, D-017).

| Geste | Route |
|---|---|
| Liste des conseils que l'acteur peut préparer (à venir d'abord) | `GET /evaluations/conseils` |
| Tableau de préparation : moyenne de la classe, élèves, appréciations manquantes (EVA-06), vie scolaire, décisions déjà prises, vœux | `GET /evaluations/conseils/{id}/preparation` |
| Décision du conseil pour un élève : appréciation, mention, décision, avis d'orientation | `PUT /evaluations/conseils/{id}/decisions` |
| Avis du conseil sur un vœu (favorable, réservé, défavorable) avec motivation | `PUT /evaluations/conseils/{id}/avis-voeux` |

## Règles tenues

- **Le serveur décide** : qui voit quels élèves (D-022), qui peut décider (`peut_decider` : direction ou professeur principal).
  Sans ce droit, l'écran est en lecture seule et ne montre aucun bouton d'écriture.
- Conseil **tenu** : une décision déjà enregistrée ne se modifie plus (bouton masqué) ; les élèves sans décision et les avis
  sur les vœux restent saisissables. Conseil **annulé** : aucune saisie. Le geste « Conseil tenu » lui-même reste sur le web.
- Absences, retards, sanctions « non communiqués » (`null`) : rien n'est affiché à leur place, jamais un zéro inventé.
- **Les mentions et décisions sont des décisions humaines (H)** : rien n'est coché ni préparé d'avance, aucune suggestion. Sans
  mention, décision ni texte, le bouton « Enregistrer » reste inactif. Les codes (`felicitations`, `passage`, `redoublement`…)
  sont ceux du serveur ; un code inconnu ou un texte trop long (2 000 / 1 000 caractères) est refusé avant l'envoi.
- Chaque enregistrement passe par une fenêtre dédiée (le geste explicite), avec clé d'idempotence liée à l'intention
  (conseil + élève, ou conseil + vœu) : rejouable après une coupure sans doublon.
- Rien n'est gardé hors ligne (préfixe `/evaluations/conseils`, jamais mis en cache).
- La planification des conseils, l'arrêt des périodes, les bulletins et les appréciations de matière restent sur le web (D-003).

## Contrat et tests

- `contrat/mobile/routes.d/conseils_classe.txt` ; fixtures `contrat/mobile/conseils_classe/` (4) rejouées par `ContratModule`.
- `ConseilClasseTest.kt` / `ConseilClasseTests.swift` : décodage (dont champs futurs et non communiqués), tri des conseils,
  libellés, validation des corps, visibilité par droit et profil.

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écran Compose et tout le Swift (CI Android et Mac).
**Non couvert (suite possible) :** appréciation générale par le professeur principal (`/eva/v6/appreciations`), relances des
appréciations manquantes (`/eva/v8/.../relances`), conseil de discipline (socle 13, D5), compte rendu et PV.
