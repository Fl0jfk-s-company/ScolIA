# Socle 11 — lot MB3b « Invitation d'un agent dans les applis » : livraison

Suite de `11_MB3A_LIVRAISON.md`. Statut : **implémenté et testé** côté serveur (banc de contrat) et cœur Kotlin ; cœur Swift écrit en miroir, **non exécuté ici** (passe Mac). Pas prêt pilote.

## Fait
| Livrable | Où |
|---|---|
| Clients `consulterInvitationAgent` (aperçu sans effet, sans session) et `accepterInvitationAgent` (nouvelle identité sans session ; identité existante avec session et `confirmer_rattachement` explicite) ; modèles alignés sur `ent-types::personnels` ; mot de passe et jeton masqués dans `toString` / `description` | `ApiClient.kt`, `Modeles.kt`, `ApiClient.swift`, `Modeles.swift` |
| Liste blanche : `POST /invitations/personnel/consulter` et `/accepter` ajoutées à `contrat/mobile/routes.txt` ; expliquées « non jouées » dans le banc Rust (jeton à usage unique, couvert par `tests_personnels_p2`) et « hors fixtures » dans les deux cœurs | `routes.txt`, `tests_contrat_mobile.rs`, `ContratMb2Test.kt` |
| Tests : Kotlin `InvitationAgentTest` (4), Swift `InvitationAgentTests` (4, miroir) | `apps/*/…` |

## Tests
- Cœur Kotlin : suite complète verte en local (`gradle -Pscolia.coreSeulement=true :core:test`).
- Banc Rust `tests_contrat_mobile` (2 tests, base locale) : verts.

## Reste pour MB3
- Écrans (Compose, SwiftUI) d'acceptation d'une invitation ouverte par App Link ; codes de rattachement famille et élève, annuaire public (socle 9 §22 ou repli local, migration 2221+) ; configuration réelle des empreintes (comptes à fournir).
