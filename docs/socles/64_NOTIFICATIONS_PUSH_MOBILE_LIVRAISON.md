# Notifications push sur téléphone (livraison)

Chaîne complète serveur → Android (FCM) et iOS (APNs). Reprend le socle 8 (« Mes notifications » : canaux, résumé quotidien, heures calmes,
derniers envois, déjà sur mobile) et ajoute ce qui manquait : **les applis ne s'inscrivaient jamais** (aucun jeton, aucune autorisation) et
le texte du push n'était neutre que pour certains types d'avis.

| Étape | État |
|---|---|
| Découvert | oui : inventaire du 2026-12-26 (aucune notification reçue sur téléphone) |
| Implémenté | oui : serveur, Android, iOS |
| Testé | cœur Kotlin (`OuverturePushTest`) et test Rust du contenu des données en local ; Swift, Compose, ent-db en CI |
| Validé | non : aucun envoi réel tant que les comptes Google et Apple ne sont pas créés |
| Prêt pilote | non (voir « Ce que Florian doit créer ») |

## Chaîne
1. **Connexion** : l'appli demande l'autorisation d'afficher des notifications (iOS : à la connexion ; Android 13+ : une fois après la
   connexion), obtient son jeton (Firebase Cloud Messaging / APNs) et l'inscrit avec `POST /devices/push` (route existante). Déconnexion :
   `DELETE /devices/push/{id}`. À chaque retour dans l'appli et à chaque jeton renouvelé, l'inscription est renouvelée (le serveur n'envoie
   qu'aux appareils vus récemment).
2. **Serveur** (`ent-db/src/notifications.rs`) : les préférences de la personne (canal push, résumé quotidien, heures calmes) décident d'un envoi.
   Pour un téléphone le texte est **toujours neutre** (« Message de l'établissement — Nouveau message — ouvrez ScolIA pour le lire. »), quel
   que soit le type d'avis. Seule donnée jointe : `cible` (`messagerie` ou `notifications`), un nom d'écran. Le navigateur garde sa règle.
3. **Toucher** : l'appli s'ouvre sur la messagerie (message) ou sur « Mes notifications » ; si la personne n'a pas la messagerie, sur « Mes
   notifications ». Le détail se lit dans l'appli, après le verrouillage biométrique.

## Réglages (simples)
Rien de nouveau à régler pour l'établissement ni pour les familles : « Mes notifications » existe (canaux, résumé quotidien, heures calmes).
Un bloc « Sur ce téléphone » indique si l'autorisation est donnée et renvoie vers les réglages du téléphone quand elle est refusée.

## Ce qui est livré
- Serveur : texte neutre pour Android et iOS, données `cible` transmises à FCM (`data`, canal `scolia_general`) et APNs (clé `scolia`).
- Android : dépendance `firebase-messaging`, initialisation **manuelle** (aucun fichier `google-services.json`, aucune clé versionnée) à partir de
  quatre valeurs passées au build ; service de réception, canal « Messages de l'établissement », autorisation Android 13, ouverture au toucher.
  Sans ces valeurs l'appli fonctionne comme avant, sans notification.
- iOS : délégué d'appli (jeton, toucher, bandeau au premier plan), autorisation, droit `aps-environment`, ouverture au toucher.

## Ce que Florian doit créer (rien n'est envoyé avant)
**Google (Android)**
1. Un projet Firebase (console.firebase.google.com), avec une appli Android d'identifiant `fr.scolia.mobile` (et `fr.scolia.mobile.debug` pour les essais).
2. Noter dans « Paramètres du projet » : l'identifiant du projet, la clé d'API Web, l'identifiant de l'appli (`1:…:android:…`) et le numéro d'expéditeur.
   Ces quatre valeurs sont passées au build Android : `-Pscolia.fcm.projectId`, `-Pscolia.fcm.apiKey`, `-Pscolia.fcm.appId`, `-Pscolia.fcm.senderId`
   (ou les variables `SCOLIA_FCM_PROJECT_ID`, `SCOLIA_FCM_API_KEY`, `SCOLIA_FCM_APP_ID`, `SCOLIA_FCM_SENDER_ID`).
3. Un compte de service avec le rôle « Firebase Cloud Messaging API Admin » et sa clé JSON ; le serveur lit `ENT_FCM_PROJECT`,
   `ENT_FCM_CLIENT_EMAIL`, `ENT_FCM_PRIVATE_KEY`.

**Apple (iOS)**
1. Le compte Apple Developer (99 €/an) de l'organisation.
2. L'identifiant d'appli `fr.scolia.mobile` avec la capacité « Push Notifications ».
3. Une clé d'authentification APNs (`.p8`, Certificates, Identifiers & Profiles → Keys) : noter son identifiant de clé (Key ID) et l'identifiant d'équipe
   (Team ID) ; le serveur lit `ENT_APNS_KEY_ID`, `ENT_APNS_TEAM_ID`, `ENT_APNS_KEY` (contenu du `.p8`), `ENT_APNS_TOPIC=fr.scolia.mobile`
   (`ENT_APNS_SANDBOX=1` pour les builds de développement).

**Serveur** : poser ces variables dans l'environnement d'exécution (jamais dans le dépôt) et `ENT_PUSH_LIVE=1`. Le même jeu sert Android et iOS.

## Décision à garder en vue
Android passe par Google (FCM) et iOS par Apple (APNs) : aucun contenu n'y transite (texte neutre, nom d'écran), seulement le jeton de l'appareil.
La question du fournisseur reste ouverte dans `docs/MOBILE.md` ; ce lot l'implémente avec les services de chaque plateforme, remplaçables derrière
`FournisseurPush`.

## Reste hors de ce lot
Pastille du nombre de notifications non lues, regroupement des avis, actions rapides depuis la notification, alertes sensibles (santé, sécurité) en priorité
critique. Dans l'appli, le message touché n'est pas ouvert directement : la messagerie s'ouvre sur sa liste.

---

# Marche à suivre : créer les trois comptes (pour quelqu'un qui n'est pas développeur)

Rien n'est envoyé tant que ces trois comptes n'existent pas : l'ENT fonctionne, les téléphones et les SMS restent simplement muets. **Tout le code
est prêt** ; il ne manque que des « clés » (de longs textes secrets) à recopier à deux endroits : l'**environnement du serveur** (là où tourne
ScolIA) et, pour Android, la **configuration de fabrication de l'appli**. Ne jamais envoyer une clé par e-mail ou par message, ni la coller dans
le dépôt : on la donne directement à la personne qui gère le serveur, ou on la saisit soi-même dans l'outil d'hébergement.

Les écrans des fournisseurs changent souvent : les intitulés ci-dessous sont ceux à chercher, pas des copies d'écran. En cas de doute, la
documentation du fournisseur fait foi.

## Essais sans compte (déjà possibles)
Sans aucune clé, le serveur peut tourner en **mode simulation** : `ENT_PUSH_DRY_RUN=1` pour les notifications du téléphone et `ENT_SMS_DRY_RUN=1`
pour les SMS. Rien ne part : les envois sont seulement notés dans le journal, ce qui permet de tester tout le parcours (réglages, heures calmes,
« Ce que j'ai reçu ») avant de créer les comptes.

## A. OVH : envoyer des SMS (environ 20 minutes, puis quelques jours si OVH demande des justificatifs)
Prévoir : une carte bancaire, les informations légales de l'établissement (nom, adresse, numéro SIRET) et un numéro de téléphone mobile pour la
double authentification.
1. Aller sur **www.ovhcloud.com**, bouton « Créer un compte » : compte **entreprise ou association**, au nom de l'organisme qui paie.
2. Dans l'espace client, onglet **Telecom → SMS**, commander un **compte SMS** (« Commander » puis choisir un pack de crédits). Un petit pack
   suffit pour les essais.
3. Dans ce compte SMS, rubrique **Expéditeurs** : créer un **expéditeur** (le nom qui s'affiche sur le téléphone, **11 caractères au plus**, lettres
   et chiffres sans espace, par exemple `SCOLIA` ou le nom court de l'établissement). OVH le valide en quelques heures à quelques jours.
4. Créer les **clés d'accès** : aller sur **api.ovh.com/createToken** (identifiants OVH). Choisir une durée **illimitée** et autoriser seulement les
   accès aux SMS : `GET /sms/*` et `POST /sms/*`. OVH affiche trois valeurs : **Application Key**, **Application Secret**, **Consumer Key**. Les
   noter tout de suite : le secret ne se réaffiche plus.
5. Noter aussi le **nom du compte SMS** (de la forme `sms-ab12345-1`, visible en haut de la page du compte SMS).
6. À donner à la personne qui gère le serveur, sous ces noms :
   `ENT_SMS_OVH_APPLICATION_KEY`, `ENT_SMS_OVH_APPLICATION_SECRET`, `ENT_SMS_OVH_CONSUMER_KEY`, `ENT_SMS_OVH_SERVICE` (le nom du compte SMS),
   `ENT_SMS_OVH_SENDER` (l'expéditeur), `ENT_SMS_OVH_ENDPOINT=ovh-eu` (Europe).
7. Vérifier avec un envoi vers son propre téléphone depuis l'espace OVH avant de brancher ScolIA. Attention : la loi interdit les SMS de
   démarchage la nuit et le dimanche ; ScolIA applique déjà ses heures calmes.

## B. Google Firebase : notifications sur les téléphones Android (environ 30 minutes, gratuit)
Prévoir : un compte Google (de préférence une adresse **de l'établissement ou de l'organisme**, pas une adresse personnelle, pour qu'elle
survive aux changements de personne).
1. Aller sur **console.firebase.google.com**, se connecter, cliquer **Créer un projet**, nom `ScolIA`, **désactiver** Google Analytics (inutile).
2. Dans le projet : **Ajouter une application → Android**. Nom du package : `fr.scolia.mobile` (exactement). Surnom libre. Cliquer « Enregistrer
   l'application », **ignorer** l'étape de téléchargement du fichier `google-services.json` (ScolIA n'en a pas besoin) et terminer.
3. Roue crantée en haut à gauche → **Paramètres du projet → Général**. Noter : **ID du projet** (Project ID), **Clé API Web** (Web API Key),
   **ID de l'application** (de la forme `1:123…:android:abc…`) et le **numéro de projet** (Project number, c'est le « numéro d'expéditeur »).
   Ces quatre valeurs vont à la **personne qui fabrique l'appli Android** (options `scolia.fcm.projectId`, `scolia.fcm.apiKey`,
   `scolia.fcm.appId`, `scolia.fcm.senderId`). Ce ne sont pas des secrets forts, mais on ne les publie pas.
4. Même page, onglet **Comptes de service → Générer une nouvelle clé privée** : un fichier `.json` se télécharge. **C'est un vrai secret** : ne le
   copier nulle part ailleurs que dans l'outil d'hébergement du serveur. Il contient trois informations que la personne qui gère le serveur
   recopie : `project_id` → `ENT_FCM_PROJECT`, `client_email` → `ENT_FCM_CLIENT_EMAIL`, `private_key` → `ENT_FCM_PRIVATE_KEY`.
5. Si Google demande d'activer l'**API Firebase Cloud Messaging** (« FCM API (V1) »), l'activer (Paramètres du projet → onglet Cloud Messaging).
6. Pour les essais sur un téléphone en mode développeur, ajouter aussi l'application `fr.scolia.mobile.debug` (même démarche que l'étape 2).

## C. Apple : notifications sur les iPhone (environ 1 heure, **99 € par an**, validation jusqu'à quelques jours)
Prévoir : un **identifiant Apple** dédié à l'organisme (pas une adresse personnelle), la double authentification activée, une carte bancaire, le
numéro **D-U-N-S** de l'organisme (gratuit, à demander sur developer.apple.com/enroll/duns-lookup si l'inscription se fait au nom d'une
organisation ; compter plusieurs jours) et une personne habilitée à engager l'organisme.
1. Aller sur **developer.apple.com/programs/enroll** et s'inscrire au **Apple Developer Program** comme **organisation** (recommandé : le compte
   survit aux changements de personne) ; payer l'abonnement annuel. Attendre l'e-mail de validation d'Apple.
2. Une fois validé, ouvrir **developer.apple.com/account → Certificates, Identifiers & Profiles → Identifiers → +** : choisir **App IDs → App**,
   description `ScolIA`, **Bundle ID** « Explicit » : `fr.scolia.mobile` (exactement). Dans la liste des capacités, cocher **Push Notifications**
   (et **Associated Domains**, déjà utilisée pour les passkeys), puis enregistrer.
3. Même espace, **Keys → +** : nom `ScolIA notifications`, cocher **Apple Push Notifications service (APNs)**, continuer, enregistrer, puis
   **Download** : un fichier `AuthKey_XXXXXXXXXX.p8` se télécharge **une seule fois** (le conserver en lieu sûr, c'est un secret).
4. Noter : le **Key ID** (10 caractères, visible sur la page de la clé et dans le nom du fichier) et le **Team ID** (10 caractères, en haut à droite
   de l'espace développeur ou dans « Membership details »).
5. À donner à la personne qui gère le serveur : `ENT_APNS_KEY_ID` (Key ID), `ENT_APNS_TEAM_ID` (Team ID), `ENT_APNS_KEY` (le **contenu** du fichier
   `.p8`, y compris les lignes `-----BEGIN PRIVATE KEY-----`), `ENT_APNS_TOPIC=fr.scolia.mobile`. Pour les essais sur un iPhone en mode
   développeur, ajouter `ENT_APNS_SANDBOX=1` (à retirer en production).
6. Pour **publier** l'appli (TestFlight puis App Store), la personne qui fabrique l'appli iPhone se connecte au même compte dans Xcode : la
   signature automatique crée les profils nécessaires, et remplace le droit de notification « développement » par « production » (voir
   `ios/App/ScolIA.entitlements`).

## D. Dernière étape, côté serveur (personne qui gère l'hébergement)
Poser les variables ci-dessus dans l'environnement du serveur (jamais dans le dépôt), puis `ENT_PUSH_LIVE=1`, **retirer** `ENT_PUSH_DRY_RUN` et
`ENT_SMS_DRY_RUN`, et redémarrer. Vérifier d'abord avec **un seul compte de test** (le sien) : se connecter à l'appli, accepter les notifications,
faire constater une absence de test, puis vérifier dans « Mes notifications → Ce que j'ai reçu » que l'avis est arrivé, avec le texte neutre
« Message de l'établissement » sur l'écran verrouillé.

## Récapitulatif : qui donne quoi, à qui
| Compte | Coût | Délai | Valeurs à transmettre | À qui |
|---|---|---|---|---|
| OVH SMS | crédits SMS (quelques centimes le SMS) | de quelques heures à quelques jours (validation de l'expéditeur) | 3 clés, nom du compte SMS, expéditeur | gestionnaire du serveur |
| Firebase | gratuit | 30 minutes | 4 valeurs (appli Android) + fichier de compte de service (serveur) | fabricant de l'appli Android ; gestionnaire du serveur |
| Apple Developer | 99 € par an | de 1 jour à 2 semaines (D-U-N-S, validation) | Key ID, Team ID, fichier `.p8` | gestionnaire du serveur ; fabricant de l'appli iPhone |

---

# Reste à basculer : les 7 appels de l'ancien chemin d'envoi (lot N11, une brique à la fois)

L'ancien chemin d'envoi (`notify_parents_mail`, `notify_parents_sms` dans `ent-db/src/service.rs`) prévient **dans la requête**, sans préférences
par canal, sans heures calmes, sans preuve. **La vie scolaire (absence, retard, justification, relance, décision d'assiduité) passe par la brique
dès le départ** ; l'ancien chemin se tait pour ces natures (jamais les deux) et la direction peut couper nature par nature. Restent 7 appels, chacun à
reprendre avec les natures, gabarits et règles de destinataires de **sa brique** (à ne pas oublier) :

| # | Appel (ligne approximative de `service.rs`) | Brique émettrice | Nature à déclarer |
|---|---|---|---|
| 1 | bulletin publié (`bulletin`) | notes et bulletins (socle 11) | `evaluations.bulletin_publie` |
| 2 | livret de compétences publié (`livret_competences`) | compétences (socle 11) | `evaluations.livret_publie` |
| 3 | réinscription confirmée (`reinscription_confirmee`) | inscriptions (socle 3) | `inscriptions.reinscription_confirmee` |
| 4 | document à signer (`doc_a_signer`) | documents et signatures (socle 7) | `documents.a_signer` |
| 5 | décision de conseil de classe (`conseil_decision`) | conseils de classe (socle 11) | `evaluations.conseil_decision` |
| 6 | carnet de correspondance, e-mail (`carnet`) | vie scolaire (socle 12) | `vie_scolaire.carnet_entree` |
| 7 | carnet de correspondance, SMS (`carnet`) | idem | idem (canal SMS, texte neutre) |

Pour chacun : déclarer la nature (urgence, sensibilité, plancher, gabarit neutre), brancher le consommateur d'événement, ajouter la ligne au
catalogue, puis seulement alors régler le défaut (`service::reglage_par_defaut`) ; un test interdit à terme tout appel fournisseur hors brique.
