# Socle 30 — CH9 : assistant sur mobile, palier 1 (livraison)

Les routes `/ia/*` acceptent déjà le jeton Bearer (CH1 à CH7b). Ce palier ajoute **un module mobile « Assistant »** (Android et iOS, fichiers neufs plus une ligne alphabétique dans `RegistreModules` et `RegistreEcrans`, aucun fichier chaud touché).

| Élément | Livré |
|---|---|
| Module | `ASSISTANT` / `assistant`, ordre 230, **personnel** avec `ia.utiliser` à la portée de l'établissement ; invisible pour familles, élèves et personnel sans le droit (tests des deux plateformes). Le serveur juge toujours. |
| Écran | Question sur les documents de l'établissement : « Demander à l'assistant » (`POST /ia/documents/question`) ou « Chercher seulement » (`POST /ia/documents/rechercher`, sans modèle). Réponse + **sources toujours montrées** ; rien trouvé = aucune réponse inventée ; mention « assistant automatique » toujours visible ; rien en cache ni en historique. |
| Tests | `AssistantTest.kt`, `AssistantTests.swift` : visibilité par profil et droit, contrôle de la question, corps envoyé (clé `question` seule, texte net), réponse avec sources, sources seules, rien trouvé, refus 403. |

**Pas dans ce palier** (CH9 suite) : carte de brouillon à confirmer avec biométrie pour N3 (`/ia/brouillons/{id}`, `POST /ia/messages/preparer`) ; dictée sur l'appareil (permission micro, reconnaissance hors ligne imposée : aucun son envoyé) ; conversations. Écrit sans compilateur Kotlin ni Swift disponible ici : la preuve est la CI Android et iOS-cœur ; les écrans SwiftUI restent à compiler à la passe Mac.
