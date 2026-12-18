# Socle 11 — lot MB3c « Écrans d'acceptation d'une invitation d'agent » : livraison

Suite de `11_MB3B_LIVRAISON.md`. Statut : **implémenté** ; logique d'écran testée (Kotlin, en local) ; écrans Compose et SwiftUI **non compilés ici** (SDK Android et Mac indisponibles) : la CI Android les compile, SwiftUI reste en passe Mac. Pas prêt pilote.

## Fait
| Livrable | Où |
|---|---|
| Logique d'écran dans les cœurs (jeton de forme exacte, parcours selon l'aperçu, contrôle de confort de la création, confirmation explicite du rattachement) ; mêmes noms et mêmes cas des deux côtés | `ParcoursInvitation.kt`, `ParcoursInvitation.swift` |
| État `invitation` du modèle : aperçu sans effet à l'ouverture du lien, acceptation par bouton ; le jeton ne vit qu'en mémoire (jamais écrit sur disque, absent de `toString`) ; un lien `/invitation-personnel?token=` valide ouvre l'écran, un code de famille (`/rejoindre?invitation=`) garde le comportement antérieur | `AppModele.kt`, `AppModele.swift` |
| Écrans : nouvelle identité (mot de passe ; nom et adresse en plus pour une invitation par QR code), identité existante (se connecter et se déverrouiller d'abord, puis confirmer le rattachement), invitation refusée (même texte quelle que soit la cause), fin (passkey à enrôler, accès réduit avant l'arrivée) | `ui/Invitation.kt`, `Invitation.swift`, aiguillage dans `Racine.kt` et `Racine.swift` |

## Tests
- Kotlin `ParcoursInvitationTest` (5) et suite du cœur : verts en local. Swift `ParcoursInvitationTests` (5) en miroir : non exécutés ici.

## Reste pour MB3
Codes de rattachement famille et élève et annuaire public (socle 9 §22 ou repli local, migration 2221+) ; configuration réelle des empreintes d'applis (comptes à fournir).
