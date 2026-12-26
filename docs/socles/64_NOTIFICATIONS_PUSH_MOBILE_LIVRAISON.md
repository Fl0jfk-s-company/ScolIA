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
