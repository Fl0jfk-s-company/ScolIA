# Socle 12, lot AS9b : alertes de suivi, export d'un signalement, dossier vu par la famille

Suite d'AS9a (`ASSIDUITE_AS9A.md`). Migration **2292**. Réf. : `12_ASSIDUITE.md` §13.4, §13.5.

## Ce que le lot fait

- **Alertes de suivi** (`ent-db/src/assiduite_as9b.rs`) : trois natures calculées sur le mois civil, avec les seuils de la règle d'assiduité en vigueur (`ent_asd_regle`, 4 / 3 / 5 par défaut) :
  - `proche_seuil` : une demi-journée non justifiée avant le seuil de signalement ;
  - `absences_repetees` : demi-journées non justifiées au seuil des absences répétées ;
  - `retards_repetes` : retards comptés (billets d'entrée, hors annulés et hors lots) au seuil des retards.
  Le recalcul est **idempotent** (une alerte par élève, nature et mois) : il met la valeur à jour, rouvre une alerte caduque, rend caduque une alerte ouverte que les faits ne justifient plus, et **ne touche jamais une alerte traitée**. Traitement avec une issue de la liste fermée (entretien prévu, famille contactée, dossier annuel ouvert, sans suite), une seule fois.
- **Aucun effet de bord** : une alerte n'écrit jamais à la famille (DA-07) et ne crée aucun signalement ; elle aide la vie scolaire à décider.
- **Export d'un signalement** : CSV (UTF-8 avec BOM, séparateur `;`, cellule neutralisée contre l'injection de formule) et PDF (une page, métadonnées déterministes), réservés à `discipline.gerer` (la direction décide et exporte), seulement pour un signalement `valide` ou `emis`, avec la trace de transmission (AS9a) quand elle existe. Réponses `no-store`, nom de fichier sans donnée personnelle.
- **Profils académiques** : le référentiel et la règle datée existent depuis AS1 (`/assiduite/profils-academiques`, `/assiduite/regles`) ; ce lot retire le manque affiché à l'écran et ne change pas ces tables.
- **Famille (mobile)** : module « Dossier d'assiduité » (Android et iOS), lecture seule, pour le profil famille : entretiens, engagements et suites que la vie scolaire a ouverts à la famille (route AS9a `GET /moi/eleves/{id}/dossier-assiduite`), jamais de note interne ni d'auteur.

## Routes (`ent-api/src/assiduite_verification.rs`)

`GET /assiduite/alertes-suivi?mois=&ouvertes=`, `POST /assiduite/alertes-suivi/recalcul?mois=`, `POST /assiduite/alertes-suivi/{id}/traitement`, `GET /vs/signalements/{id}/export.csv`, `GET /vs/signalements/{id}/export.pdf`. Droits : `assiduite.suivre` (alertes), `discipline.gerer` (export). Aucun contrôle de rôle codé en dur dans la route.

## Écrans

- Web : page `/web/assiduite/alertes` (calcul à l'ouverture, traitement en un geste), liens de l'accueil Assiduité, boutons « Exporter en PDF / CSV » sur un signalement validé ou transmis.
- Mobile : un module famille par plateforme ; ordre d'affichage 135, priorité 12. L'empreinte du contrat des espaces (`contrat/mobile/regles/espaces_fnv.txt`) change volontairement (le profil famille gagne un module).

## Limites assumées

- Le recalcul se fait à l'ouverture de la page des alertes (pas de tâche planifiée) : une vie scolaire qui n'ouvre pas la page ne voit pas l'alerte.
- Mois civil uniquement (le mois glissant d'un profil académique n'est pas appliqué aux alertes).
- Pas de choix du référent dans l'écran web du dossier annuel (API seulement) ; pas de ré-authentification par passkey à la validation d'un signalement ; export au format générique, pas au format exact d'un outil académique.
- Swift et Jetpack Compose ne sont compilés que par la CI (pas de chaîne locale) ; les tests Kotlin du cœur tournent localement.

## Tests

`ent-db/src/tests_assiduite_as9b.rs` (base, CI) : alertes idempotentes et traitement (droits, issue inconnue, double traitement, alerte traitée conservée), export (droits, statut, trace de transmission). Unitaires : neutralisation CSV, PDF, libellés ; web : phrases d'alerte, adresses d'export ; Kotlin et Swift : module famille seulement, lecture de la réponse, chronologie.
