# Socle 38, examens : module mobile « Examens » (Android et iOS) — livraison

Module **« Examens »** (`MODULE_EXAMENS` / `.examens`, ordre 207), **famille** seulement, lecture seule. Pour chaque enfant (sélecteur d'enfant) :
- **Convocations** (`GET /examens/mes-convocations`, EX6) filtrées sur l'enfant, dans l'ordre chronologique : jour et heure de Paris, durée, salle et table (« Salle à venir » tant qu'elle n'est pas attribuée), matériel, aménagements prévus, mention « modifiée depuis la première publication ».
- **Certifications** (`GET /examens/eleves/{id}/certifications`, EX14) : résultat, date, niveau, attestation disponible.
- **Cérémonie de remise** (`GET /examens/eleves/{id}/invitations`, EX15) : date, lieu, état, réponse de présence, accord de publication (mineur), opposition au droit à l'image.

## Choix
- **Lecture seule** (D-003) : l'accord de publication, l'opposition et la réponse à l'invitation engagent la famille ; ils restent sur le web (PR 534), une mention le dit à l'écran.
- **Aucune lecture en cache hors ligne** (résultats d'un élève, aménagements prévus).
- Le serveur juge qui peut lire (un tiers reçoit « introuvable », l'écran affiche l'erreur) ; l'écran n'applique aucune règle d'examen.
- **Élèves** : module non proposé aux élèves dans ce lot (leur lien à l'élève passe par `me.eleve_id`, à ajouter avec les écrans élève) ; ils utilisent le web.
- Ordre d'affichage 207 : entre « Documents » (205) et « Mes notifications » (210), qui doit rester juste avant « Mon compte ».

## Fichiers
- Android : `core/.../Examens.kt` (modèles, logique pure, appels, déclaration), `core/src/test/.../ExamensTest.kt` (6 tests), `app/.../ecrans/Examens.kt` (Compose), une ligne dans `RegistreModules.kt` et `RegistreEcrans.kt`.
- iOS : `ScolIACore/Examens.swift`, `ScolIAUI/Examens.swift` (SwiftUI), `Tests/ScolIACoreTests/ExamensTests.swift` (miroir des tests Kotlin), une ligne dans chaque registre.

## Vérifié
- Android : `./gradlew -Pscolia.coreSeulement=true :core:test` : 201 tests verts, dont les 6 nouveaux et le test d'architecture du registre.
- **Non compilé en local** : l'écran Compose (le dépôt Google Maven est refusé dans le conteneur) et tout le code iOS (aucun Swift disponible). La CI (`mobile-android`, `mobile-ios-coeur`) est le premier verdict ; l'interface SwiftUI ne compile que sur Mac (`docs/MOBILE.md` §11).
