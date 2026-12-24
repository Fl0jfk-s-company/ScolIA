# Socle 45 — CDI sur mobile, comptoir : livraison (lot BIB9, côté appli)

Module `CDI_COMPTOIR` « Comptoir du CDI » (Android Kotlin/Compose et iOS SwiftUI), registre de modules, ordre d'affichage 260,
**sans route serveur neuve** : il consomme les routes de `ent-api/src/cdi.rs` (BIB2). Visible du **personnel qui a le droit
`cdi.preter`** (affichage seulement : le serveur reste seul juge de chaque appel, D-017).

| Geste | Route |
|---|---|
| Scanner la carte de l'emprunteur : nom, catégorie, nombre de prêts sur le maximum, retards | `POST /cdi/comptoir/emprunteur` |
| Ses prêts en cours (avec titres, au comptoir seulement) | `POST /cdi/comptoir/prets-en-cours` |
| Scanner un exemplaire : prêt | `POST /cdi/prets` |
| Dérogation (retard, maximum atteint) avec motif de 3 à 300 caractères | `POST /cdi/prets` + `derogation_motif` |
| Mode « Retour » : scanner un exemplaire rendu | `POST /cdi/retours` |
| Prolonger un prêt | `POST /cdi/prets/{id}/prolongation` |
| Mode « Vérifier » : état d'un exemplaire (disponible, prêté, mis de côté, en réparation…) | `GET /cdi/exemplaires/par-code/{code}` |

## Règles tenues

- **Le jeton de la carte est un secret (R-CDI9)** : il ne voyage que dans le corps d'un `POST` (jamais dans une URL), n'est gardé qu'en
  mémoire (ni sauvegarde d'état, ni cache, ni journal : `CodeCdi.Carte` et `CodeCdi.carte` n'affichent pas le jeton), disparaît avec
  « Terminer ce passage ».
- Un code lu est **reconnu tout seul** : 64 caractères hexadécimaux = carte, sinon code-barres d'exemplaire. Caméra : CODE 128, CODE 39,
  EAN-13 et QR (zxing sur Android, AVFoundation sur iOS : `ScannerQR` reçoit la liste des formats). Saisie à la main possible.
- **La dérogation ne se propose que sur un refus 409 qui la prévoit** (« … déroger avec un motif ») ; un exemplaire déjà prêté, perdu
  ou réservé à une autre personne se lit tel quel. Le motif est exigé (3 à 300 caractères, une ligne) avant l'envoi, dans une
  fenêtre dédiée.
- Un retour d'exemplaire qui n'était pas prêté est une **anomalie consignée**, jamais un blocage (R-CDI23) : l'écran le dit.
- Aucune liste nominative de retardataires (R-CDI4) : l'écran ne montre que l'emprunteur identifié par sa carte.
- Écritures avec clé d'idempotence liée à l'intention (rejouable après une coupure sans doublon). Rien n'est gardé hors ligne
  (préfixe `/cdi/`).
- Le catalogage, les cartes, les séries de classe, les réservations du personnel et les bilans restent sur le web (D-003).

## Contrat et tests

- `contrat/mobile/routes.d/cdi_comptoir.txt` ; fixtures `contrat/mobile/cdi_comptoir/` (6) rejouées par `ContratModule` sur les deux
  plateformes.
- `CdiComptoirTest.kt` / `CdiComptoirTests.swift` : décodage, requêtes émises (jeton dans le corps, pas dans l'URL), dérogation,
  classement des codes, visibilité par droit et profil.

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écran Compose et tout le Swift (CI Android et Mac).
**Non couvert (suite possible) :** prêt à l'internat (`POST /cdi/prets/internat`), inventaire et récolement au scanner (BIB9 suite),
avis « ta réservation est disponible » (notifications, MB9).
