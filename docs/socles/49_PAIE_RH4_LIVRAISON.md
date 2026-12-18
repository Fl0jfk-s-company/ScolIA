# Socle 49 (paie) — livraison du module temps et variables : RH4a, RH4b, RH4c, routes HTTP, écrans web et mobile

Les fonctions serveur (`ent-db`) sont versées avec la PR 488 (RH3b, RH4a, RH4b, RH4c, migrations 2987 à 2989). Cette livraison ajoute les routes, les écrans web et les écrans mobiles du même module.

## Serveur (`ent-db`, déjà dans ENT)

- **RH4a** (`paie_rh4.rs`) : période de paie par employeur et par mois (`ouverte` ou `arretee`), collecte **rejouable sans effet** des faits du mois (éléments de paie du socle 15, heures validées), variables en `brouillon`, `validee` ou `annulee` (jamais supprimées), fait tardif d'un mois arrêté reporté en régularisation dans la période ouverte (R-RH15).
- **RH4b** (`paie_rh4b.rs`) : décision de prime ou d'indemnité par la direction (`paie.variables.decider`, jamais pour soi, R-RH16) ; variables posées à la main (retenue, acompte, avance, indemnité de transport : montant et motif) ; contestation par le salarié concerné (les autres reçoivent 404), réponse de la gestion ; **nouveau** `rh_mes_periodes_a` : les périodes où j'ai au moins une variable vivante.
- **RH4c** : contrôles de la période (fonction pure de `domain-eleve`), motivation d'une anomalie bloquante, arrêté (`paie.arreter`, refusé à qui a ses propres variables dans la période, R-RH22) et réouverture motivée (refusée si un calcul de paie existe pour le mois ou si un mois suivant est arrêté).

## Routes HTTP (`ent-api/src/paie_rh_temps.rs`)

Aucun contrôle de rôle dans la route : l'autorité est `ent-db`. Réponses `Cache-Control: no-store`.

| Lot | Routes |
|---|---|
| RH3b | `GET /rh/compteurs/regles-acquisition`, `PUT /rh/compteurs/{code}/regle-acquisition`, `POST /rh/acquisitions`, `POST /rh/salaries/{id}/compteurs/{code}/conges/{absence}/decompte` et `/recredit`, `GET` et `POST /rh/salaries/{id}/heures`, `POST /rh/heures/{id}/decision` et `/annulation`, `POST /rh/regimes-temps/{id}/regularisation`, `GET /rh/salaries/{id}/regularisations`, `POST /rh/regularisations/{id}/decision` |
| RH4a | `GET` et `POST /paie/periodes`, `POST /paie/periodes/{id}/collecte`, `GET` et `POST /paie/periodes/{id}/variables`, `POST /paie/periodes/{id}/validation-variables`, `POST /paie/variables/{id}/annulation` |
| RH4b | `POST /paie/decisions`, `POST /paie/variables/{id}/contestation`, `GET /paie/periodes/{id}/contestations`, `POST /paie/contestations/{id}/reponse`, `GET /paie/mes-periodes`, `GET /paie/periodes/{id}/mes-variables` |
| RH4c | `GET /paie/periodes/{id}/controles`, `POST /paie/periodes/{id}/anomalies-motivees`, `POST /paie/periodes/{id}/arret`, `POST /paie/periodes/{id}/reouverture` |

Test `tests_paie_rh_temps` (labo) : sans session 401 ; professeur et comptabilité 403 sur chaque route de gestion ; les trois routes « moi » répondent sans 403 à un compte sans fiche de salarié.

## Web (Leptos, `web/crates/ent-web-app/src/modules/paie_variables/`)

- `/web/paie/variables` (RH-W2 et RH-W3) : ouvrir la période, collecter, valider les brouillons, poser une retenue, un acompte, une avance ou une indemnité de transport, décider une prime ou une indemnité, annuler une variable (motif), répondre aux contestations, motiver une anomalie bloquante, **arrêter** (bouton seulement sans anomalie bloquante non motivée) et rouvrir. Accès : `paie.variables.gerer` ou `paie.arreter` ; les formulaires de décision et d'arrêté selon `paie.variables.decider` et `paie.arreter`. Les salariés sont désignés par leur matricule. Aucune rémunération n'est affichée.
- `/web/rh/mes-variables` (RH-W1) : mes variables du mois, contestation tant que le mois est ouvert.
- `/web/rh/temps` (RH-W1 et RH-W2) : déclarer, valider, refuser (motif obligatoire) et annuler les heures complémentaires et supplémentaires d'un salarié, mois par mois. Accès : `rh.temps.gerer` ou `rh.temps.valider`.
- Modèle d'écran pur (`modele.rs`) avec tests natifs : montants saisis, durées, phrases de quantité, règle d'arrêt, gestes permis.

## Mobile (RH-M1)

- Android : `PaieVariables.kt` (cœur) et `MesVariablesPaie.kt` (écran dans « Mon compte », personnel seulement). iOS : `PaieVariables.swift` et `MesVariablesPaie.swift`. Mes variables du mois et contestation ; jamais de cache hors ligne ; une clé d'idempotence par intention de contestation.
- Contrat : fixtures `contrat/mobile/paie_variables/`, liste blanche `contrat/mobile/routes.d/paie_variables.txt`, test de contrat `ent-types` (`variables_mobiles`), tests `PaieVariablesTest` (Kotlin) et `PaieVariablesTests` (Swift). Les tâches de gestion (arrêté, décisions) restent sur le web (D-003).

## État

- Implémenté : routes, écrans web, écrans mobiles. Testé en local : compilation et Clippy des crates concernés, tests natifs du modèle d'écran. Les tests de base de données et les tests mobiles tournent en CI ; les écrans n'ont pas encore été essayés dans un navigateur ni sur un appareil (clavier, 375 px, axe-core, lecteur d'écran à faire avant « validé »).
- Hors lot : ré-authentification par passkey sur l'arrêté, pièce justificative d'une variable manuelle, notification du salarié (socle 8), lancement du calcul depuis les variables arrêtées (`/paie/calculs`, autre fil).
