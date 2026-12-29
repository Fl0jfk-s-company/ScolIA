# Applis mobiles ScolIA — architecture commune

Date : 2026-11-06 — branche `ent-mobile`. Références : D-003 (une appli par plateforme, tous rôles, version quotidienne), D-009 (passkey obligatoire), D-011 (session mobile longue), D-012 (un établissement par adresse, rattachement par invitation / QR), D-013 (passkey liée à `scolia.fr`), D-017 (droits portés par les actions), `SOCLE1_SECURITE.md` E7/E8.

**Niveau atteint** : *implémenté* ; cœurs Kotlin et Swift *testés* (tests unitaires) ; interfaces Compose et SwiftUI **non compilées** dans le conteneur (voir « Vérifications »). Rien n'est validé sur appareil, ni prêt pilote.

## 1. Organisation du code

| | Android (`ent-rust/apps/android/`) | iOS (`ent-rust/apps/ios/`) |
|---|---|---|
| Cœur testable sans SDK | module Gradle `:core` (Kotlin JVM 17) | cible SwiftPM `ScolIACore` (Foundation, compile sous Linux) |
| Interface | module `:app` (Jetpack Compose, Material 3) | cible `ScolIAUI` (SwiftUI) + appli `App/` (XcodeGen `project.yml`) |
| Versions minimales | Android 9 (API 28), compile/target 35 | iOS 17 |
| Build | `./gradlew assembleDebug test` | `xcodegen generate` puis Xcode ; `swift test` pour le cœur |

Le cœur est **identique dans sa forme** sur les deux plateformes (mêmes noms, mêmes règles, mêmes tests) :

| Fichier (Kotlin / Swift) | Rôle |
|---|---|
| `Modeles` | DTO JSON copiés de `ent-api` (`dto.rs`, `routes.rs`, `roles.rs`, `ent-types`) : session, `/auth/me`, droits, EDT, appel, famille, absences, notes, devoirs, cahier de textes, messagerie, annonces, appareils |
| `ApiClient` | client typé, transport injectable (OkHttp / URLSession en vrai, faux serveur en test), traduction des erreurs (401 → session perdue, 403 → refus serveur, hors ligne…), encodage des chemins, aucune redirection suivie, jeton jamais journalisé |
| `Capacites` | `/auth/me` + `/roles/mes-droits` → profil et liste d'écrans |
| `Rattachement` | lecture d'un lien d'invitation, d'un QR code ou d'une saisie |
| `Passkey` | pont entre le JSON WebAuthn de `webauthn-rs` et l'API native |
| `Session` | parcours de connexion, coffre à jeton, push (interface), état de connexion |
| `HorsLigne` | cache de lecture, cloisonné par établissement et utilisateur |

La couche API est **écrite à la main** à partir des DTO (pas de génération : l'API n'a pas de schéma OpenAPI). Les tests de désérialisation reprennent le JSON réel du serveur ; un test « aller-retour » contre `ent-api` (comme `contre_backend.rs` côté web) reste à écrire (voir §9).

## 2. Écrans par rôle

Le serveur décide de tout (D-003) : la liste d'écrans n'est qu'un **affichage** ; un écran affiché à tort reçoit un 403, géré proprement.

| Profil (déduit de `role` + droits) | Écrans (ordre de la barre ; 4 onglets, le reste dans « Plus ») |
|---|---|
| Élève (`eleve`, ou `eleve_id` présent) | Accueil, EDT, Messages, Notes, Cahier de textes, Mon compte |
| Famille (`parent`) | Accueil, **Absences** (justification), Messages, Notes, EDT, Cahier de textes, Mon compte — choix de l'enfant, droits par enfant (`peut_voir_notes`, `peut_justifier_absence`) |
| Professeur (`prof`) | Accueil (cours du jour), **Appel**, Messages, EDT, Cahier de textes (classes des séances du jour), Mon compte |
| Vie scolaire (`cpe`, ou rôle libre avec `appel.verifier` / `absences.lire` portée établissement, D-017) | Accueil, Vie scolaire (absences à traiter), Messages, EDT, Mon compte |
| Direction (`admin`, `direction`) | Accueil, Vie scolaire, Messages, EDT, Mon compte |
| Autre personnel | Accueil, Messages, EDT, Mon compte (+ Vie scolaire selon droits) |
| Passkey à enrôler (`portee = enrolement`) | **uniquement** l'écran d'enrôlement (D-009) |

Écrans livrés et API utilisées :

| Écran | API |
|---|---|
| Rattachement | `GET /auth/etablissement` (vérifie l'adresse, récupère le nom) |
| Connexion | `POST /auth/passkey/login/start` + `/finish` ; `POST /auth/login` (secours, second facteur) ; `GET /auth/me` ; `GET /roles/mes-droits` |
| Enrôlement passkey | `POST /auth/passkey/register/start` + `/finish` (mot de passe actuel exigé par le serveur) |
| Accueil | `GET /edt/mes-creneaux?jour=` (professeur), `GET /annonces` (personnel), `GET /eleves/{id}/annonces` (élève, famille) |
| Appel | `GET /edt/mes-creneaux?jour=`, `POST /appels`, `POST /appels/{id}/lignes`, `POST /appels/{id}/clore` (**confirmation** avant clôture) |
| Vie scolaire | `GET /vs/absences` (lecture ; traitement sur le web) |
| Absences (famille) | `GET /famille/enfants`, `GET /famille/enfants/{id}/resume`, `POST /absences/{id}/justifier` |
| Notes | `GET /eleves/{id}/notes` |
| Cahier de textes | `GET /cahier/mon-cahier?du=&au=&eleve_id=` (élève, famille), `GET /cahier/seances?du=&au=` (personnel : ses propres séances) ; quatorze jours avant et après |
| EDT | `GET /eleves/{id}/edt?jour=`, `GET /edt/mes-creneaux?jour=` |
| Messagerie | `GET /messages/fils`, `GET /messages/fils/{id}`, `POST /messages/fils/{id}/repondre` (**confirmation** avant envoi). Famille et élève : nouveau message (`GET /famille/enfants?pour=messagerie`, `POST /messages/fils`, confirmation). Pièces jointes reçues : `GET /messages/pieces/{id}`, affichées dans l'appli sans copie durable |
| Mon compte | `GET /auth/sessions`, `DELETE /auth/sessions/{id}` (révoquer un autre appareil), `POST /auth/logout` ; ajout d'une passkey (mot de passe actuel) tant qu'il n'y en a aucune |
| Matériel (personnel ; socle 44, M6) | `GET /materiel/biens/scan?etiquette=`, `POST /materiel/interventions` (**confirmation** avant envoi, clé d'idempotence rejouée si l'issue est incertaine), `GET /materiel/interventions`. Scan du code `MAT:<étiquette>` (zxing / AVFoundation) ou saisie ; panne sur un bien ou sur un lieu. Prêts, inventaire, réservations et file de suivi : web. |
| Orientation (élève et famille ; socle 37) | `GET /orientation/eleves/{id}/rencontres`, `GET /orientation/eleves/{id}/entretiens`, `POST /orientation/rencontres/{id}/reponse` (famille : confirmer la date proposée ou la décliner avec un motif, clé d'idempotence). Rencontre obligatoire (3e, 2de) et entretiens d'orientation ; jamais les points abordés, les suites seulement si l'équipe les a partagées (R-OR20). Carnet de l'élève : `GET` et `POST /orientation/carnet` (nature, visibilité préréglée « équipe », titre, contenu ; la famille lit ce qui lui est partagé ; « formation » et « document » : web). Vœux : web. Fixtures : `contrat/mobile/orientation/`. **Non compilé ici** : vérifié par la CI mobile. |
| Formulaires (famille, élève ; socle 18) | `GET /frm/a-repondre`, `GET /frm/{id}/eleves/{eleve_id}`, `POST /frm/{id}/repondre` (**confirmation** avant envoi, clé d'idempotence rejouée si l'issue est incertaine). Questions affichées selon les conditions du serveur ; texte, nombre, échelle, date, heure, choix, oui/non, prise de connaissance. **Grilles, classements et accords (autorisations) : sur le web** ; si l'une est obligatoire, l'envoi est refusé avec ce message. Jamais en cache hors ligne. |
| Visio (personnel, famille, élève ; socle 33, VI9) | Salles du jour, appels entre collègues, salle d'attente, admission par l'hôte : `/visio/*` (`socles/33_VISIO_VI9_MOBILE_LIVRAISON.md`). Jeton média jamais conservé. |
| Déclarer un accident (personnel habilité ; socle 34) | `GET /eleves/search`, `POST /sante/accidents` (confirmation). Registre et assurance : web. |
| Signaler un harcèlement (élève, famille, personnel ; socle 13, D9) | `GET /discipline/signalements/miens`, `POST /discipline/signalements` (confirmation). Traitement : web. |
| Mes punitions (personnel ; socle 13, D2) | `/discipline/punitions/miennes`, `a-suivre` (vie scolaire) et « faite ». Replanifier, lever, annuler : web. |
| Objets confisqués (`punitions.donner`) | `GET`/`POST /discipline/confiscations`, `POST …/{id}/rendre`. |
| Fiche d'urgence d'un élève (`sante.urgence.ouvrir`) | `POST /sante/eleves/{id}/urgence` avec motif : accès journalisé, rien gardé sur le téléphone. |
| Familles à prévenir (`notifications.avis_voir` ; socle 8) | `/notifications/a-prevenir`, `bilan`, `sms-recus` : noter l'appel, classer le SMS. Journal et réglages : web. |
| Message à tous (`notifications.diffuser` ou `.valider` ; socle 8) | `/notifications/diffusions*` : aperçu puis confirmation, validation, annulation, qui a lu. |
| Mise à jour requise (426) | aucune : écran bloquant, lien vers le magasin d'applis |

**Saisie de notes (MB2 puis palier « notes eva », 2026-11-27)** : l'ancien écran appelait `POST /eleves/{id}/notes`, fermée côté serveur (410, V0 D1), et a été retiré en MB2 ; il est remplacé par l'écran « Saisir des notes » sur la grille d'évaluation `/eva/*` (cours, période, création, saisie par lot avec versions et conflits, publication confirmée ; `docs/socles/11_MB_NOTES_EVA.md`). Le banc MB2 l'a détecté, avec deux autres écrans cassés (cahier de textes du personnel sans classe : 403 ; annonces de l'établissement pour une famille ou un élève : 403), corrigés.

Hors périmètre mobile (restent sur le web, D-003) : création de fil avec choix des destinataires, **envoi** de pièces jointes, signature du carnet, factures, internat, cantine, PAI, réinscription, séjours, décisions de vie scolaire. Ces fonctions existaient dans les prototypes ; elles pourront revenir au cas par cas, après arbitrage.

## 3. Navigation

- Android : activité unique, état dans `AppModele` (ViewModel), aiguillage `RacineScolIA` → coquille `NavigationBar` (4 onglets + menu « Plus »), retour système géré (`BackHandler`). Pas de bibliothèque de navigation (moins de dépendances).
- iOS : `RacineScolIA` → `TabView` (iOS regroupe au-delà de 5 onglets), `NavigationStack` par onglet.
- Aiguillage commun : pas d'établissement → rattachement ; pas de session → connexion ; session mais app verrouillée → verrou biométrique ; `portee = enrolement` → enrôlement ; sinon onglets du rôle.

## 4. Connexion, session, révocation

1. **Passkey d'abord** (D-009) : e-mail mémorisé (D-011), `passkey/login/start` avec `client: "mobile"`, signature native, `passkey/login/finish` → jeton.
   - Android : Credential Manager (`androidx.credentials`, services Play pour Android 9–13) ; le JSON WebAuthn est passé tel quel (`publicKey` extrait des options) puis normalisé vers la forme attendue par `webauthn-rs` (identique au client web `ent-web-app/src/noyau/webauthn.rs`).
   - iOS : `ASAuthorizationPlatformPublicKeyCredentialProvider` (rp `scolia.fr`) ; challenge et identifiants décodés en base64url, réponse réencodée.
   - Les deux refusent un `rpId` autre que `scolia.fr` avant d'appeler le système (défense en profondeur ; le serveur reste juge).
2. **Secours mot de passe** : `POST /auth/login` (`client: "mobile"`) ; si `mfa_required`, second facteur passkey ; aucun jeton stocké avant la fin du second facteur.
3. **Session mobile longue** (D-011, A3 : 90 jours glissants, plafond 1 an côté serveur) ; jeton opaque en `Authorization: Bearer`.
4. **Stockage du jeton** : Android → chiffré AES-256-GCM par une clé non exportable de l'Android Keystore (préférences privées, exclues des sauvegardes) ; iOS → Keychain `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` (ni iCloud, ni migration). Un jeton par établissement.
5. **Déverrouillage biométrique** : à l'ouverture et après 5 min en arrière-plan (empreinte / visage / code de l'appareil : `BiometricPrompt` `BIOMETRIC_STRONG | DEVICE_CREDENTIAL`, `LAContext.deviceOwnerAuthentication`). Pas de second déverrouillage juste après une connexion. C'est un verrou d'interface : la clé du jeton n'est pas (encore) liée à la biométrie (piste : `setUserAuthenticationParameters` / `SecAccessControl .userPresence`).
6. **Révocation** : tout 401 efface jeton **et** cache hors ligne et ramène à la connexion (téléphone perdu révoqué depuis le web ou un autre appareil). Écran « Mon compte » : liste des appareils et révocation des autres sessions. Déconnexion : `POST /auth/logout` puis effacement local, même hors ligne.

## 5. Rattachement à l'établissement (D-012)

- **Lien d'invitation** (principal) : `https://<etab>.scolia.fr/rejoindre?invitation=<code>` ouvert par App Links (Android, `autoVerify`) / Universal Links (iOS, `applinks:*.scolia.fr`).
- **QR code** : même URL, lue par zxing (Android, Apache-2.0, sans service Google) ou AVFoundation (iOS).
- **Saisie** : `lpnb` ou `lpnb.scolia.fr`.
- **Recherche par nom ou ville** : **non livrée**, API absente (voir §9).
- Règles de lecture (testées) : `https` seulement ; hôte sous `.scolia.fr` ; pas d'identifiants, pas de port ; sous-domaines techniques refusés (`www`, `api`…) ; schéma personnalisé refusé (détournable) ; code d'invitation borné (`[A-Za-z0-9_-]{8,128}`), sinon ignoré. L'adresse est ensuite vérifiée par `GET /auth/etablissement`.
- Plusieurs établissements mémorisés (parent d'enfants dans deux établissements) ; une session par établissement.
- Labo local : uniquement en build Debug, `http://10.0.2.2:3001?etablissement_id=…` (Android) / `http://127.0.0.1:3001?…` (iOS).
- Le code d'invitation est lu mais **pas encore consommé** : l'API d'acceptation d'invitation n'existe pas (§9).

## 6. Notifications push

Interface prête (`FournisseurPush`), implémentation par défaut inactive. À la connexion, si un jeton d'appareil est disponible, `POST /devices/push` (`platform` `android`/`ios`, `app_id`) ; la réponse ne renvoie que l'identifiant de l'inscription (MB0, DS3), gardé par établissement (`MemoirePush`) ; **à la déconnexion, `DELETE /devices/push/{id}`** avant `POST /auth/logout` (DS4, palier MB1 client). Fournisseur **non choisi** (FCM, APNs direct, relais, UnifiedPush…) : à arbitrer (RGPD, dépendance Google/Apple). Le contenu des notifications ne doit pas porter de données sensibles (titre générique, détail après ouverture authentifiée).

## 7. Hors ligne (minimal, lecture seule)

- Lectures mises en cache : EDT, cahier de textes, notes, enfants, fils de messages. Pas d'écriture différée (appel, justification, messages exigent le réseau).
- Réseau d'abord ; cache en secours **uniquement** si le réseau ou le serveur est indisponible ; bandeau « Hors ligne — données du … ».
- Clé = établissement + utilisateur + chemin (pas de lecture du cache d'un autre compte, testé).
- Android : fichiers chiffrés (clé Keystore dédiée), dossier `noBackupFilesDir`, noms hachés. iOS : protection `complete`, exclus de la sauvegarde, noms hachés.
- Effacé à la déconnexion et à tout 401.
- **Date de fin sur chaque entrée (DA1, palier MB1 client)** : minuit (fuseau de l'appareil) pour l'EDT, les créneaux et l'appel ; 24 h au plus pour le reste. Une entrée échue n'est jamais servie ; purge au démarrage, à chaque reprise de session et à chaque retour au premier plan ; une entrée d'un format antérieur (sans date de fin) est effacée. Les baux de MB7 remplaceront ce plafond provisoire.

## 8. Sécurité et accessibilité

- Pas de sauvegarde cloud ni transfert d'appareil (Android `allowBackup=false` + règles d'extraction ; iOS `ThisDeviceOnly`).
- HTTPS seul, autorités système seulement (pas de CA utilisateur) ; texte clair autorisé seulement pour `10.0.2.2`/`localhost` en Debug.
- Android `FLAG_SECURE` (pas de capture ni d'aperçu) ; iOS : contenu masqué hors premier plan.
- Pas de cookies, pas de cache HTTP disque (iOS `ephemeral`), aucune redirection suivie (le jeton ne part pas ailleurs).
- `toString` / `description` des types sensibles masquent jeton et mot de passe (testé).
- Libellé d'appareil (User-Agent) affiché en texte brut tronqué (E8).
- Confirmation humaine avant clôture d'appel et envoi de message.
- Accessibilité : tailles de texte du système respectées (Dynamic Type / `sp`), cibles ≥ 48 dp, libellés et états pour les boutons d'appel (`contentDescription`/`stateDescription`), titres marqués (`heading` / `.isHeader`), erreurs annoncées (`liveRegion` / annonce VoiceOver), éléments de liste combinés. **Non vérifié** avec TalkBack / VoiceOver réels.

## 8 bis. Contrat d'API mobile appliqué par les applis (palier MB1 client, 2026-11-27)

- `X-ScolIA-Appli: android/<version> (build <n>)` ou `ios/<version> (build <n>)` sur **toute** requête (aucun identifiant d'appareil) : le serveur répond alors par l'enveloppe d'erreur codée (`11_MB1_SERVEUR_LIVRAISON.md`).
- `Idempotency-Key` (UUID v4) sur toute écriture authentifiée hors `/auth/*` ; une clé par intention ; un nouvel essai de la même intention repasse la même clé (paramètre `cle` des méthodes d'écriture des deux cœurs), le serveur rejoue la première réponse.
- Erreurs : `{ "erreur": { code, message, champs, reessayer_apres_s, trace } }` lu par les deux cœurs ; 401 `session.expiree`/`session.revoquee` → session perdue (purge) ; 401 `auth.refusee` → simple refus (pas de purge) ; depuis MB2 le serveur pose `session.expiree` sur tout jeton mort, `/auth/*` compris ; 426 → `AppliTropAncienne` ; 429 → `DebitDepasse` avec délai ; 4xx → refus avec `code`, `champs`, `reessayer_apres_s`. Repli sur le texte court des routes plus anciennes ; jamais de JSON ni de HTML brut affiché.
- Transport Android : `HttpsURLConnection` (D-062, OkHttp retiré), 10 s de connexion, 15 s de lecture (§5.8), aucune redirection suivie, HTTPS seul hors labo debug. iOS : `URLSession` éphémère, 15 s.
- Android cible l'**API 36** (DA2), bord à bord et retour prédictif déclarés.
- **MB2 (2026-11-27)** : `ent-rust/contrat/mobile/` contient la **liste blanche** des routes appelables par les applis (`routes.txt`) et une **fixture dorée** par route jouée (réponse réelle du serveur sur un établissement de labo, normalisée). Le banc serveur (`ent-api/src/tests_contrat_mobile.rs`) compare la forme des réponses aux fixtures et vérifie la **parité** web/appli (même statut, même corps, pour 9 personas × les lectures des applis) ; les cœurs Kotlin (`ContratMb2Test`) et Swift (`ContratMb2Tests`) décodent chaque fixture avec la vraie méthode du client et vérifient que chaque requête est dans la liste blanche. Changer un DTO : CI rouge côté serveur ; régénérer (`ENT_CONTRAT_ECRIRE=1`) sans mettre à jour les cœurs : CI rouge côté applis dès qu'un champ requis disparaît ou change de type (un champ ajouté, ou renommé alors qu'il a une valeur par défaut côté client, passe : décodage tolérant voulu). Détail : `socles/11_MB2_LIVRAISON.md`.
- **Parité complète et clés non lues (2026-11-28, complément de MB2)** : `ent-api/tests/parite_mobile.rs` compare, pour les 12 personas du labo (remplaçant, AED, professeur d'une autre classe, parent séparé, parent interdit et élève majeur restent à semer), la session web et une session ouverte par l'appli sur chaque lecture de la liste blanche et ses cibles (lié, non lié, autre établissement, inexistant ; l'autre établissement doit répondre comme l'inexistant), joue 88 écritures refusées (même refus, enveloppe codée, objets visés relus identiques, puis témoins autorisés) et échoue si une route de `routes.txt` n'y a pas de ligne. Côté cœurs, `ContratClesTest` (Kotlin) et `ContratClesTests` (Swift) listent toute clé non nulle d'une fixture que le modèle ne lit pas : un champ renommé côté serveur n'est plus invisible ; exceptions motivées dans `contrat/mobile/cles_ignorees.txt` (dont 46 écarts Android / iOS à aligner). Détail : `socles/11_MB2_PARITE_COMPLETE.md`.
- **Clés gardées par intention** (`ClesIntention`, MB2) : ouvrir, marquer et clore un appel, justifier une absence et répondre à un fil gardent leur clé après un échec incertain (réseau, 5xx, 429, 409 en cours) ; un nouvel essai rejoue au lieu d'exécuter deux fois. Mémoire du processus ; les opérations différées durables restent pour MB7.
- **Bandeaux** (MB2) : « Session courte » quand la session n'a pas été ouverte par passkey (le serveur lui donne la durée du web, MB0) ; « Téléphone sans verrouillage » quand l'appareil n'a ni code ni biométrie (l'appli ne peut alors pas se verrouiller).
- **Build Debug et passkeys** : le build Debug a l'identifiant `fr.scolia.mobile.debug` ; une passkey native n'y fonctionne que si `assetlinks.json` déclare aussi ce paquet et son empreinte de signature debug (M1). Sans cela, se connecter au labo par mot de passe.
- **Invitation** (lien ou QR) : le code est lu et validé, jamais mémorisé ni envoyé, tant que le serveur n'a pas de route d'activation (M2 ci-dessous).

## 8 ter. Ajouter un module mobile (registres, 2026-12-12)

Refactor sans changement visible de `PLAN_DECOUPE_MOBILE` (D1 en partie, D3). Un module = **des fichiers neufs**, plus au plus une ligne alphabétique dans chaque registre :

| Quoi | Android | iOS |
|---|---|---|
| Identité (id, titre, ordre, icône) et règle de visibilité | `core/.../<Module>.kt` : `val MODULE_X = Module(...)` + `declarer(MODULE_X) { c -> ... }` | `ScolIACore/<Module>.swift` : `static let` dans une extension de `Module` + `DeclarationModule(...)` |
| Registre des déclarations | une ligne dans `RegistreModules.kt` | une ligne dans `RegistreModules.swift` |
| Écran | `EcranDeclare(MODULE_X) { m, c, ouvrir -> ... }` dans le fichier du module | `EcranDeclare(.x) { ctx in ... }` dans le fichier du module |
| Registre des écrans | une ligne dans `RegistreEcrans.kt` | une ligne dans `RegistreEcrans.swift` |
| Icône | nom neutre (`liste`, `calendrier`, `personne`…) résolu dans `Racine.kt` ; un nom neuf = une ligne | `symbole` SF Symbols dans la déclaration |
| Routes et clés ignorées | `contrat/mobile/routes.d/<module>.txt`, `cles_ignorees.d/<module>.txt` | idem (mêmes fichiers) |

Ne plus modifier `Capacites`, le `when` d'`EcranModule`, `icone()`, `routes.txt` ni `cles_ignorees.txt`. Le test de caractérisation `CapacitesCaracterisationTest` / `CapacitesCaracterisationTests` fige l’espace des 19 modules d’origine (20 avec Autorisations, famille seulement ; empreinte mise à jour) sur 4 096 jeux de droits par profil (empreinte FNV-1a partagée : `contrat/mobile/regles/espaces_fnv.txt`) ; `RegistreModulesTest` garde identifiants et ordres uniques. Si un module neuf change volontairement l'espace d'un profil, mettre à jour l'empreinte **dans la même PR, avec la justification de droits**. Les paliers D2 (client et modèles éclatés), D4 et D5 restent à faire.

**Premier degré (socle 50, E50-8, 2026-12-19)** : module `École` (Android et iOS) : appel par demi-journée, cahier journal, livret par période, équipe de classe (lecture), sur les routes `/ecoles/*` ; liste des routes dans `contrat/mobile/routes.d/ecole.txt`. Détail : `socles/50_PREMIER_DEGRE_E50_8_LIVRAISON.md`.

**Élève et personnes (socle 4, 2026-12-26)** : famille, « Signaler un changement » (`/dossier/demandes-famille/mes`, déposer, relire, retirer) et « Procurations » (`/famille/procurations`, demander, relire, révoquer) ; personnel, « Appeler la famille » sur la fiche élève (`/dossier/eleves/{id}/joignables`, à la demande, appel par `tel:`) ; accueil (`accueil.remise`), vérification d'une carte de retrait depuis « Remise d'un élève » (scan QR ou saisie, `POST /accueil/cartes-retrait/verifier`). Écritures confirmées, lectures directes (aucun cache), routes dans `contrat/mobile/routes.d/`. **Restent** : fixtures dorées de ces routes (banc serveur), compilation et essai des écrans.
## Santé « famille et remise », récolement CDI (2026-12-26)

- Infirmerie (`sante.registre.saisir`) : depuis un élève présent, fiche « Famille et remise » : joignables avec appel d'un geste (`tel:`), journal des appels, demande de rappel, information neutre, remise contrôlée (preuve « remis à », pas de signature sur tablette) et présentation refusée. Routes `GET /sante/mouvements/{id}/famille`, `POST …/famille/{appels,rappel,information}`, `POST …/remise[/refus]`. Aucune donnée de santé hors ligne (hors fiches de sortie, plus bas).
- CDI : module « Inventaire du CDI » (`cdi.exemplaires`) : `GET /cdi/recolements`, `POST /cdi/recolements/{id}/scans`, `GET …/bilan` (ouverture et clôture : web). Comptoir, mode « Vérifier » : un ISBN scanné cherche la notice (`GET /cdi/notices?q=`).
- **Contrat** : routes dans `contrat/mobile/routes.d/{sante,cdi_comptoir}.txt` ; fixtures dorées `contrat/mobile/sante_famille/` et `cdi_recolement/` (données fictives), vérifiées contre les types du serveur par `ent-db/tests/contrat_mobile_sante_s2b.rs` et `ent-types/tests/contrat_mobile_cdi_recolement.rs` (`ENT_ECRIRE_FIXTURES=1` pour réécrire), décodées par les deux cœurs. Elles ne sont pas jouées en HTTP par le banc de parité (qui ne lit que `routes.txt`).
- **Non compilé** (ni Gradle ni Xcode).

## Fiches d'urgence hors ligne des sorties (socle 34, S7-min, SAN-223 ; 2026-12-27)

Android et iOS, pour l'encadrant : écran « Voyages », bouton « Garder les fiches d'urgence (hors ligne) » sur une sortie prête ou en cours (le serveur juge : porteur, responsable ou encadrant ; chaque remise est tracée). Route `POST /sante/sorties/{id}/fiches-hors-ligne`, sans modification du serveur. **Seule donnée de santé gardée sur l'appareil.**

- **Contenu** : la réponse du serveur telle quelle (joignables, consignes « sorties », trousses, numéros, filigrane), rien d'ajouté.
- **Chiffrement** : Android, cache de l'appli (AES-256-GCM, clé Keystore non exportable, `noBackupFilesDir`) ; iOS, AES-GCM CryptoKit (clé au Keychain `WhenUnlockedThisDeviceOnly`) dans le cache `complete`, exclu des sauvegardes.
- **Effacement** : à `efface_apres` (retour + 24 h, borné à 14 jours ; jamais servi ensuite, fichier purgé au démarrage et au retour au premier plan) ; à la déconnexion, au 401 et au retrait de l'établissement ; en ligne (démarrage, retour au premier plan, refus d'une nouvelle remise) quand la sortie n'est plus prête, en cours ou rentrée avec volet ouvert (`GET /voyages/{id}`, puis `GET /sante/sorties/{id}/recapitulatif` à la rentrée), ou quand l'utilisateur ne l'encadre plus ; bouton « Effacer de ce téléphone ».
- **Sans réseau au démarrage** : l'écran de connexion propose les fiches gardées, derrière le verrou de l'appareil ; **sans verrou configuré, elles ne s'ouvrent pas** (données de santé).
- **Écran** : filigrane nominatif du serveur ; `FLAG_SECURE` (Android), contenu masqué hors premier plan (iOS ne bloque pas les captures d'écran) ; `toString` / `description` masqués.
- **Contrat** : `routes.d/sante.txt`, fixtures `contrat/mobile/sante_fiches_sortie/` vérifiées par `ent-db/tests/contrat_mobile_sante_s7.rs` et décodées par les deux cœurs.
- **Limites** : des fiches échues restent chiffrées sur le disque tant que l'appli n'est pas rouverte ; pas de saisie de premiers secours ni de trousses (SAN-222, SAN-224) dans l'appli ; **non compilé** (ni Gradle ni Xcode).

**Mes rendez-vous (socle 19, AG4, 2026-12-26)** : tous les profils. Liste triée (actions d'abord), choix d'un créneau, refus d'une demande reçue, annulation, « Je ne peux plus », marquage tenu / non venu et jusqu'à trois créneaux proposés par l'hôte ; la famille demande un rendez-vous. Heures de Paris, gestes confirmés, aucun cache. API : `GET /agenda/rdv`, `/agenda/rdv/hotes`, `POST /agenda/rdv/demandes`, `/agenda/rdv/{id}/…` (`contrat/mobile/routes.d/mes_rendez_vous.txt`). Proposer un nouveau rendez-vous : web. **Restent** : fixtures dorées, compilation et essai des écrans.

## 9. API manquantes ou à adapter pour le mobile

| # | Besoin | État | Proposition |
|---|---|---|---|
| M1 | Associations de domaine pour les passkeys natives (`rp_id = scolia.fr`) | absent | servir `https://scolia.fr/.well-known/assetlinks.json` (paquet `fr.scolia.mobile` + empreinte SHA-256 du certificat de signature) et `/.well-known/apple-app-site-association` (`webcredentials` + `applinks` pour `/rejoindre`) ; ajouter l'origine `android:apk-key-hash:<…>` à `ENT_RP_ORIGINS` (déjà supporté par `ent-auth`) |
| M2 | Acceptation d'une invitation (lien / QR) | absent | `GET /auth/invitation/{code}` (public, limité en débit : établissement, rôle attendu, expiration) puis rattachement / création de compte (D-013) |
| M3 | Recherche d'établissement par nom ou ville | absent | annuaire public minimal (`GET /etablissements?q=`) au niveau ENT, sans donnée personnelle |
| M4 | Attestation de l'appli (E7 : `client = mobile` déclaré par le client) | à faire | Play Integrity / App Attest à la création de session mobile ; sinon durée web |
| M5 | Désinscription push | **fait** (serveur MB0, applis MB1 client) | `DELETE /devices/push/{id}` appelé à la déconnexion ; révocation de session en cascade côté serveur (DS1) |
| M6 | Absences de l'enfant (historique, pas seulement « à justifier ») | partiel | liste paginée famille, ou exposer `/eleves/{id}/demi-journees` dans le résumé |
| M7 | Marquer une notification comme lue | absent (aucune route `/notifications/{id}/…` ; pour les messages, l'ouverture d'un fil semble marquer lu, à vérifier) | route dédiée ; compteur de non-lus pour l'accueil |
| M8 | Accueil mobile agrégé | optionnel | `GET /mobile/accueil` (cours du jour, non-lus, absences à justifier) : 1 appel au lieu de 3–4 |
| M9 | Pagination et `If-None-Match` | absent | pagination de `/messages/fils`, ETag sur les lectures mises en cache |
| M10 | Saisie de notes depuis le mobile | **portée sur `/eva/*`** (palier « notes eva ») | corrections motivées, import et historique restent sur le web ; saisie différée durable avec MB7 |
| M11 | Test de contrat mobile | **fait** (MB2) | fixtures dorées `ent-rust/contrat/mobile/` décodées par les deux cœurs, banc de parité, liste blanche |
| M12 | Signature du carnet, pièces jointes, nouveau fil | existe | non porté (web) ; à réévaluer |

Aucune modification du backend n'a été faite dans ce chantier. Depuis : enveloppe d'erreur codée et `Idempotency-Key` (MB1 serveur), désinscription push et durée mobile réservée à la passkey (MB0).

## Périscolaire et transports (socle 43, E1 mobile)

Deux modules pour le personnel : « Activités » (droit `periscolaire.lire` ou `periscolaire.gerer` : séances à appeler, appel présent / absent / excusé, rejouable) et « Transports » (`transport.lire` ou `transport.gerer` : qui monte à quel arrêt, par jour). API : `GET /periscolaire/activites`, `/activites/{id}/seances`, `/activites/{id}/inscriptions`, `GET`/`POST /periscolaire/seances/{id}/appel`, `GET /transports/lignes`, `/transports/lignes/{id}/montees`. Création, inscription, abonnement et import restent sur le web (D-003). Cœurs Kotlin et Swift testés ; écrans non compilés ici.

Famille (lot P1, ajouté) : module « Activités de l'enfant » (profil famille) : inscrire ou retirer l'enfant (la demande vaut autorisation ; liste d'attente si complet), prochaines séances sur 30 jours avec séances annulées signalées. API : `GET /famille/periscolaire/activites`, `/calendrier`, `POST /famille/periscolaire/activites/{id}/inscription`, `/inscriptions/{id}/retrait`. Cœurs Kotlin (testé) et Swift (non exécuté ici, pas de chaîne Swift) ; écrans non compilés ici.

## 10. Vérifications (2026-11-06, conteneur Linux, deuxième passe)

| Élément | Résultat |
|---|---|
| Android `:core` | `./gradlew :core:test` : **34 tests verts** (Kotlin 2.2.21, JDK 21, cible 17), dont 7 sur `Capacites` (écrans selon les droits) |
| Android `:app` (compilation) | **`assembleDebug` OK** (APK debug ~31 Mo) et **`assembleRelease` OK** (R8 + ProGuard, APK non signé ~4,5 Mo) ; SDK 35, build-tools 35.0.0, AGP 8.11.1, Gradle 8.14.3 |
| Android `:app` (tests sans appareil) | **8 tests Compose verts** (`EcransComposeTest`, JVM + Robolectric 4.14.1, SDK 34 simulé) : rattachement refusant une adresse hors `scolia.fr`, connexion (passkey d'abord, mot de passe en secours), verrou, enrôlement bloquant, navigation professeur / famille / rôle libre selon les droits, appel complet (marquage puis clôture **seulement après confirmation**) |
| Android lint | `lintDebug` : **0 erreur**, 19 avertissements (versions de bibliothèques plus récentes, `SharedPreferences.edit` KTX, icône d'appli absente, orientation fixe) |
| iOS `ScolIACore` | chaîne Swift 6.1.2 pour Linux (tar officiel `download.swift.org`) : `swift test` : **31 tests verts** (28 + 3 ajoutés pour les droits) |
| iOS `ScolIAUI` + `App` | **non compilé** (pas de SDK iOS hors macOS) ; `swiftc -parse` : syntaxe valide sur les 6 fichiers |
| Sur appareil / émulateur | **rien** (passkeys, biométrie, QR, App Links, TalkBack non essayés) |

### Ce que cette passe a changé
- **Écrans selon les droits du serveur** : `Capacites` (Kotlin et Swift) ne contient plus aucun nom de rôle pour le personnel ; modules calculés depuis `/roles/mes-droits` (action + portée) : `Appel` = `absences.lire` avec portée « mes classes/groupes » ou `absences.declarer` ; `Vie scolaire` = `absences.lire` portée établissement, `appel.verifier`, `absences.justifier` ou `assiduite.signaler` ; `Saisie de notes` = `notes.saisir` ; `Cahier de textes` = portée enseignant ; `Messages`, `EDT`, `Mon compte` pour tout le personnel. Un rôle libre créé par l'établissement (D-017) obtient donc les bons écrans (test dédié). **Exception documentée** : élève et famille, pour qui `droits_effectifs` renvoie une liste vide par conception (lien légal, hors rôles libres) : seul `/auth/me` (`role` ou `eleve_id`) les distingue. `Profil` se réduit à `ELEVE / FAMILLE / PERSONNEL` (choix de la source des données).
- `FLAG_SECURE` posé aussi sur les boîtes de dialogue Compose.
- Premier build réel de `:app` : aucune correction de code n'a été nécessaire pour compiler.

### CI GitHub (palier MB1 client)
Le workflow `ent-rust.yml` lance `mobile-android` (validation du wrapper Gradle, `:core:test`, `:app:testDebugUnitTest`, `:app:lintDebug`, `:app:assembleRelease`, SDK 36) et `mobile-ios-coeur` (`swift test` dans l'image `swift:6.1-noble`) sur ENT et sur toute branche dont le diff touche `ent-rust/apps/**`, `ent-rust/contrat/**` (fixtures MB2) ou le workflow ; leurs résultats figurent dans le commentaire de veille. L'interface SwiftUI reste en passe Mac (§11).

### Captures d'écran en CI (2026-12-19, à relire à l'œil)
Aucun écran mobile n'avait été vu sur un appareil. Deux jobs de `ent-rust.yml`, **non bloquants** (`continue-on-error`, absents de la synthèse, jamais sur `merge_group`), rendent les écrans principaux et publient les PNG en artefact (14 jours) :

| Job | Artefact | Comment |
|---|---|---|
| `mobile-android-captures` | `captures-android` | Roborazzi 1.52.0 (bibliothèque seule, sans plugin) sur Robolectric, rendu natif, 411×891 dp. Code : `app/src/apercus/kotlin/…/CapturesEcransTest.kt`, compilé **seulement** avec `-Pscolia.captures=true` (le build requis ne change pas). |
| `mobile-ios-captures` | `captures-ios` | `xcodebuild test` sur simulateur iPhone (runner `macos-15`), cible `ScolIAUITests` ajoutée à `Package.swift` **seulement** si `SCOLIA_CAPTURES` est défini ; vues hébergées dans une `UIWindow` 393×852 pt. `AppModele.brancherPourCaptures` est le miroir d'Android `brancherPourTest`. |

Les deux rejouent les **fixtures dorées** du contrat mobile (`ent-rust/contrat/mobile`, `route` → `corps`) : mêmes JSON que le serveur, données fictives. Pour chaque persona (professeur, vie scolaire, direction, famille, élève) : la coquille puis chaque module que ses droits ouvrent, plus rattachement, connexion et verrou. Un fichier `<persona>__routes_sans_fixture.txt` liste les appels sans fixture (écran affiché en erreur 404) : ce sont les fixtures à écrire. Ce ne sont **pas** des tests de non-régression visuelle (pas de comparaison à une référence).
**État : écrit mais jamais compilé ni exécuté** (ni SDK Android, ni Xcode dans les conteneurs de travail). Le premier run de CI fait foi ; corriger les jobs avant de les rendre bloquants.

### Lancer les vérifications
```
# Android (JDK 17+, Android SDK 36 : ANDROID_HOME ou local.properties sdk.dir=…)
cd ent-rust/apps/android
./gradlew :core:test :app:testDebugUnitTest :app:assembleDebug :app:lintDebug
# Sans SDK Android : ./gradlew -Pscolia.coreSeulement=true :core:test
# Si Maven Central répond 429 (limite de débit) : miroir au choix, hors dépôt (~/.gradle/init.d).
#   Robolectric tourne hors ligne : son image Android (android-all-instrumented) est une dépendance
#   Gradle (configurations imageRobolectric-*), donc couverte par ce miroir et par le cache Gradle de la CI.

# iOS, cœur seul (Linux ou Mac, Swift 5.9+)
cd ent-rust/apps/ios && swift test
# Sans chaîne Swift locale (conteneur) : docker run --rm -v "$PWD":/src:ro swift:6.1-noble \
#   bash -c "cp -r /src /tmp/w && cd /tmp/w && swift test"
```

### Hôtes réseau nécessaires (conteneur à accès limité)
`dl.google.com` (SDK Android et dépôt Google Maven : AGP, androidx, Compose), `download.swift.org` (chaîne Swift Linux), plus Maven Central / `plugins.gradle.org` (ouverts par défaut, mais Maven Central peut limiter le débit : voir ci-dessus).

## 11. Suites proposées

1. **Sur un Mac (Xcode 16+, SDK iOS 18)** : `brew install xcodegen && cd ent-rust/apps/ios && xcodegen generate && open ScolIA.xcodeproj` ; lancer le schéma `ScolIA` sur simulateur iPhone (iOS 17+) ; `swift test` pour le cœur ; corriger les erreurs de compilation de `ScolIAUI` (jamais compilé : attendre un jeu d'erreurs de type isolation `@MainActor`/Sendable, API SwiftUI, `AuthenticationServices`) ; vérifier le labo local (`http://127.0.0.1:3001?etablissement_id=<uuid>`). Ajouter ensuite des tests d'interface (XCUITest) et la signature (équipe Apple, `aps-environment` seulement quand le push sera choisi).
2. **Android sur émulateur / appareil** : `./gradlew :app:installDebug` (API 28+, services Play pour les passkeys) contre le labo (`http://10.0.2.2:3001?etablissement_id=<uuid>`) ; essais TalkBack ; tests instrumentés Compose (`androidTest`) pour le parcours complet.
3. M1 (associations de domaine) : préalable à toute passkey native, y compris le build Debug (`fr.scolia.mobile.debug`).
4. M2 + M4, puis choix du fournisseur push.
5. Liaison de la clé du jeton à l'authentification de l'appareil.

## 12. Revue indépendante (2026-11-06) — corrigé / restant

Corrigé après revue :
- un mauvais mot de passe (401 sans jeton) n'est plus traité comme une session perdue : message « identifiants », jeton existant conservé (tests ajoutés des deux côtés) ;
- verrou Android : `BIOMETRIC_WEAK | DEVICE_CREDENTIAL` sur Android 9–10 ; déverrouillage automatique **seulement** si aucun verrou n'est configuré (sinon on reste verrouillé) ; même règle sur iOS (`passcodeNotSet`) ;
- recréation de l'activité Android : plus de reverrouillage ni de retraitement du lien d'invitation ;
- boutons masqués par une liste (validation de l'appel, saisie de notes) ; marges système et clavier (edge-to-edge) ;
- saisie de notes : saisies remises à zéro au changement de devoir, confirmation récapitulative, pas de double envoi, valeurs non finies refusées ;
- pas de double envoi de message / de justification ; confirmation avant révocation d'un appareil (iOS : seul le bouton est actif) ; 401 pendant une révocation → session perdue ;
- annulation (« Réessayer », changement d'enfant) : plus de faux message d'erreur ni de bascule « hors ligne » ; données de l'enfant précédent masquées pendant le rechargement ;
- iOS : `ASAuthorizationController` retenu pendant la requête ; permission caméra demandée, aperçu redimensionné, message si caméra indisponible ; jetons Keychain purgés au premier lancement (ils survivent à la désinstallation) ; boîtes de dialogue posées sur la liste ; état d'appel inconnu affiché sans sélection ;
- retrait d'un établissement : confirmation, révocation serveur au mieux, cache et e-mail mémorisé effacés ;
- changement d'établissement : la reprise en cours est annulée (pas d'état d'un autre établissement) ; démarrage hors ligne : message explicite ;
- `toString` / `description` de la requête et de la réponse de connexion sans jeton ; OkHttp exposé au module `app` ; `POST_NOTIFICATIONS` et `aps-environment` retirés tant que le push n'est pas choisi ; orientations iPad.

Restant (non bloquant, à traiter ; la compilation Android est faite, celle d'iOS reste à faire sur Mac) :
- démarrage à froid hors ligne : le cache n'est pas accessible tant que `/auth/me` ne répond pas (prévoir un `Me` mis en cache) ;
- Xcode 16 (SDK iOS 18) recommandé (isolation `@MainActor` des vues) ;
- build Debug Android (`fr.scolia.mobile.debug`) : à déclarer aussi dans `assetlinks.json` pour tester passkeys et App Links ;
- une seule instance de transport HTTP à partager (OkHttp / URLSession) ;
- iOS au-delà de 5 onglets (famille : 7) : onglet « Plus » système, à remplacer éventuellement par un menu maison comme sur Android ;
- clé du jeton non liée à la biométrie (§4).

## Ajouts du 2026-12-18 (écrans à concevoir, socles 3, 7 et 20)

| Écran | Rôle | Doc |
|---|---|---|
| Mon courrier (ordre 240) | personnel avec `documents.courrier.gerer` | `socles/07_COURRIER_MOBILE_LIVRAISON.md` |
| Réinscription (ordre 193) | famille | `socles/03_REINSCRIPTION_MOBILE_LIVRAISON.md` |
| Mes rendus (ordre 194) | élève | `socles/20_REMISE_COPIE_MOBILE_LIVRAISON.md` |

Le bouton « rejoindre » de la visio d'un rendez-vous (`POST /visio/rdv/{creneau_id}/rejoindre`, socle 33) n'est **pas** codé : la route rend une adresse LiveKit et un jeton, et la salle exige le SDK LiveKit natif (Kotlin et Swift), une dépendance à valider (identité, licence, activité, dépendances, sécurité : règle « briques libres » de `CLAUDE.md`). Décision à prendre avant tout code.

## Ajouts du 2026-12-26 (socle 28, MS8 à MS10 : aide, état du service, support)

| Écran | Qui | Ordre | Routes |
|---|---|---|---|
| Aide (recherche, état du service, prise en main, nouveautés, fiches) | tout le monde | 145 | `/aide`, `/aide/recherche`, `/aide/suivi`, `/etat-service`, `/etat-service/alerte` |
| Support ScolIA (accès de l'équipe, demandes) | personnel avec `support.demander` | 139 | `/support*`, `/auth/passkey/confirmer/*` |

- **« ? » sur chaque écran** : `Aide.ecranWeb` relie l'écran de l'appli à l'adresse web que le serveur connaît (36 écrans, un test échoue si un nom change). Un écran absent de la table renvoie à l'aide générale.
- **Bandeau de service** : lu dans `GET /portail/session` (champ `service`) à l'ouverture de l'appli, il mène à l'écran « Aide ». L'état du service n'est jamais mis en cache.
- **Accès de l'équipe ScolIA** : l'accord exige la passkey (`POST /auth/passkey/confirmer/*`, preuve à usage unique) ou le mot de passe ; un refus ou une coupure se fait d'un geste. Le mot de passe est effacé de l'écran dès l'envoi et n'apparaît dans aucune trace. L'affichage dépend de `peut_autoriser`, le serveur reste seul juge.
- **iOS, correctif** : `SessionPortail` déclarait des clés en `snake_case` alors que le décodeur commun les convertit déjà ; la porte fermée et la lecture seule n'étaient donc jamais lues. Les clés explicites sont retirées et le test passe désormais par le décodeur de l'appli.
- Restent sur le web : le taux de prise en main, le rapport mensuel et la liste des intervenants habilités.
- `:app` (Android) et les cibles Swift ne sont compilés qu'en CI ; le cœur Android est testé en local.
