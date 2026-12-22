# Socle 33 (VI1c) — « Rejoindre » la visio d'un rendez-vous, mobile : livraison

**Statut : implémenté, non testé sur appareil.** Le cœur (Kotlin, Swift) est testé par les fixtures du contrat ; les écrans Compose et SwiftUI et le SDK média sont vérifiés par la CI de compilation seulement.

## Ce qui est livré
- Bouton **Rejoindre** sur mon rendez-vous parents-professeurs réservé (écran Rencontres, Android et iOS), proposé de 15 min avant le début jusqu'à la fin. Indicatif : le serveur reste juge.
- Route unique `POST /visio/rdv/{creneau_id}/rejoindre` (serveur existant, `crates/ent-api/src/visio.rs`) : réponse `attente` (salle d'attente, message affiché) ou `admis` (adresse `wss://`, salle, jeton court).
- Média : SDK LiveKit natif officiel, licence Apache-2.0. Android `io.livekit:livekit-android:2.32.0` (Maven Central ; sa seule dépendance hors Central, `audioswitch`, vient de JitPack, dépôt limité au groupe `com.github.davidliu`) ; iOS `client-sdk-swift` ≥ 2.21.0 (Swift Package Manager).
- iOS : le SDK est branché dans l'appli (`App/SalleVisioLiveKit.swift`, `project.yml`) et injecté par `SalleVisioConfig` ; `Package.swift` reste sans dépendance native pour que `swift test` tourne sous Linux.
- Permissions : micro (Android `RECORD_AUDIO`, iOS `NSMicrophoneUsageDescription`) et caméra, demandées à l'entrée en salle.

## Sécurité
- Adresse du serveur média refusée si elle n'est pas `wss://`.
- Le jeton n'est ni affiché, ni journalisé (`toString` / `description` masqués), ni conservé : pas de cache hors ligne.
- Aucune clé média dans l'appli : le jeton est émis par le serveur ENT après contrôle (rendez-vous réservé par moi, fenêtre, droit `visio.entrer`).
- Écran masqué en capture sur iOS (`masqueSiCapture` hérité de l'écran Rencontres).

## Contrat
`contrat/mobile/visio_rdv/{attente,admis}.json` produits par un test Rust (`visio::tests_contrat_mobile`) à partir du type serveur, décodés par les clients Kotlin et Swift.

## Reste (hors périmètre)
- Côté enseignant (admettre, couper un micro) : web. Visio de classe et d'équipe : lots suivants.
- Essai sur appareils réels et réglage réseau (TURN) à faire avec le serveur média déployé.

## Corrections après contre-revue (2026-12-22)

- **Adresse du serveur média** : `ENT_LIVEKIT_URL` peut s'écrire en `https://` ou `wss://` ; le serveur en déduit l'adresse HTTP de l'API (fermeture des salles) et l'adresse WebSocket rendue à l'appli (`adresses_serveur_media`, testée).
- **Fenêtre du bouton** alignée sur le serveur : 10 minutes avant le début, jusqu'à 15 minutes après la fin.
- **Salle d'attente** : l'appli redemande à entrer toutes les 7 secondes tant que l'écran reste ouvert, et ouvre la salle dès l'admission.
- **Permissions** : micro et caméra sont traités séparément ; le refus de l'un laisse l'autre et la connexion, avec un message précis. Les erreurs d'activation des pistes sont capturées.
- **Ouvert, à décider** : l'entrée et l'admission côté enseignant n'ont encore aucun écran (les routes `rejoindre` et `admettre` existent). Tant qu'il n'existe pas, un parent qui appuie sur « Rejoindre » reçoit « l'hôte n'est pas encore arrivé ». Le bouton n'est pas masqué : il sera utile dès que l'écran enseignant (web) sera livré.
- **Ouvert, mineur** : le bouton apparaît aussi pour un rendez-vous en présence, faute de champ « mode » sur le créneau.
