# Socle 30 — CH9 : assistant sur mobile, palier 1 (livraison)

Les routes `/ia/*` acceptent déjà le jeton Bearer (CH1 à CH7b). Ce palier ajoute **un module mobile « Assistant »** (Android et iOS, fichiers neufs plus une ligne alphabétique dans `RegistreModules` et `RegistreEcrans`, aucun fichier chaud touché).

| Élément | Livré |
|---|---|
| Module | `ASSISTANT` / `assistant`, ordre 230, **personnel** avec `ia.utiliser` à la portée de l'établissement ; invisible pour familles, élèves et personnel sans le droit (tests des deux plateformes). Le serveur juge toujours. |
| Écran | Question sur les documents de l'établissement : « Demander à l'assistant » (`POST /ia/documents/question`) ou « Chercher seulement » (`POST /ia/documents/rechercher`, sans modèle). Réponse + **sources toujours montrées** ; rien trouvé = aucune réponse inventée ; mention « assistant automatique » toujours visible ; rien en cache ni en historique. |
| Tests | `AssistantTest.kt`, `AssistantTests.swift` : visibilité par profil et droit, contrôle de la question, corps envoyé (clé `question` seule, texte net), réponse avec sources, sources seules, rien trouvé, refus 403. |

**Palier 2 (même PR)** : 
- *Message préparé* : « Préparer un message à une famille » (choix de l'élève par la recherche existante, consigne sans donnée d'élève, `POST /ia/messages/preparer`) puis **carte de confirmation** (`GET /ia/brouillons/{id}`) : aperçu écrit par le serveur, « Confirmer l'envoi » = **déverrouillage de l'appareil** (empreinte, visage ou code) puis `POST …/confirmer` à **corps vide** ; la session passkey reste exigée par le serveur (N3). Texte modifié depuis l'aperçu : nouvel aperçu à relire. « Abandonner » : `POST …/abandonner` (204).
- *Dictée sur l'appareil* : bouton « Dicter » sur la question et la consigne. Android : `createOnDeviceSpeechRecognizer` (API 33+), sinon pas de bouton ; iOS : `requiresOnDeviceRecognition = true`, sinon pas de bouton. Jamais de reconnaissance en ligne ; micro demandé au premier usage (`RECORD_AUDIO`, `NSMicrophoneUsageDescription`, `NSSpeechRecognitionUsageDescription`). Logique pure (`Dictee`) testée ; l'absence de trafic réseau tient à l'API locale imposée (non mesurable en test unitaire).
- Tests : `AssistantBrouillonTest(s)`, `DicteeTest(s)`.

**Reste** : conversations ; mesure réseau de la dictée sur appareil réel (passe Mac / appareil). Écrit sans compilateur Kotlin ni Swift ici : la preuve est la CI Android et iOS-cœur ; les écrans SwiftUI (dont la dictée) restent à compiler à la passe Mac.
