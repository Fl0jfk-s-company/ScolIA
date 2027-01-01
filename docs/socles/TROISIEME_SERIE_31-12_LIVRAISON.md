# Troisième série de petits lots (31 décembre 2026)

Restes de l'audit `RECOMPTE_808_LOTS_2026-12-31.csv`. Migrations 7847 à 7849.

## Fait

| Fiche, lot | Ce qui est ajouté |
|---|---|
| 33 VI2 | « Envoyer à l'hôte seulement » dans la conversation ; préférences micro, caméra, audio seul avant d'entrer (web). |
| 33 VI3 | Élève « suit à distance » : saisie et levée dans la visio, mention sur la feuille d'appel. L'historique des connexions existait déjà. |
| 34 S2 | « Urgence en classe » sur la feuille d'appel Android et iOS. Avis aux familles par issue, réglable (défaut : rentré et secours oui, retour en classe non), jamais pour un passage confidentiel. Événements `sante.arrivee` et `sante.issue`. |
| 35 IN5 | La famille accuse réception d'une convocation et d'un relevé ; l'équipe le voit. Avis aux personnes dont la signature est attendue. |
| 32 ET13 | Plusieurs photos deviennent un seul PDF, depuis Android et iOS. |
| 43 PS9 | Le texte d'engagement accepté est figé sur l'inscription à une offre de partenaire et affiché à l'équipe. |

## Laissé de côté

| Reste | Pourquoi |
|---|---|
| 34 S2, audiences des consignes (SAN-111) | Liste fermée existante ; réglage à préciser, plus gros qu'un reste. |
| 35 IN9, délégation de lecture à une personne de confiance | Ouvre un nouvel accès à un tiers : un lot à part avec sa propre revue. |
| 32 ET2, reconduction des éléments | Suppose de partager un fichier entre deux espaces et de compter les références avant tout effacement. |
| 32 ET2, vue « comme un élève » | Les élèves n'ont pas encore d'accès aux espaces (lot ET2b). |
| 43 PS6 | État comparatif, proposition d'aide et heures des intervenants supposent des données qui n'existent pas encore. |
| 43 PS7 | Places réservées et place proposée avec délai touchent le placement, le tirage et la liste d'attente : à faire ensemble. |
| 43 PS9, forum | La réunion d'information existe déjà (date de nature « réunion » de l'offre) ; le marquage d'intérêt au forum reste à faire. |

## Vérification

Voir le message d'envoi à la contre-relecture. Les écrans Android (module `app`) et iOS ne se compilent pas dans
l'environnement de ce fil (dépendance hors réseau autorisé, pas de compilateur Swift) : la CI les vérifie.
