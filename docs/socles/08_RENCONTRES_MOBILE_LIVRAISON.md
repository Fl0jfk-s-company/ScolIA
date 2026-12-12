# Socle 8 (S28) : rencontres parents-professeurs sur mobile, livraison

**Date :** 2026-12-12. **Conception :** `08_NOTIFICATIONS.md` / `communication_s28` (rencontres, créneaux, réservation). **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** implémenté, cœur Kotlin testé en local ; écran Compose rejoué par la CI Android ; Swift (cœur et SwiftUI) non exécuté ici, rejoué par la CI iOS cœur et la passe Mac ; **non validé sur appareil**.

## Ce qui est livré (Android Kotlin et iOS Swift, miroirs)

Module **« Rencontres »** (`Module.RENCONTRES` / `.rencontres`), proposé à la **famille** seulement.

| Besoin | Réalisation |
|---|---|
| Rencontres ouvertes pour mes enfants | `GET /famille/rencontres` |
| Créneaux de chaque enseignant de la classe | `GET /famille/rencontres/{id}/enfants/{eleve_id}/creneaux` : libre, le mien, réservé par l'autre responsable ; l'indisponible n'est pas listé |
| Réserver | `POST /rencontres/creneaux/{id}/reserver` (corps `eleve_id`), **confirmation** avant envoi, clé d'idempotence rejouée si l'issue est incertaine |
| Annuler le mien | `POST /rencontres/creneaux/{id}/annuler` (corps vide : une famille ne donne pas de motif) |

## Règles

- Le serveur reste juge : rencontre ouverte, un seul rendez-vous par heure, créneau déjà pris, appartenance de l'enfant. Son message est affiché tel quel.
- Un créneau pris par l'autre responsable du foyer n'est ni réservable ni annulable d'ici.
- Heures affichées dans le fuseau de l'appareil. Rien en cache hors ligne (disponibilités changeantes). L'organisation, le planning et la présence restent sur le web (D-003).
- Pas de nouvelle fixture dorée ni de ligne dans `routes.txt` (comme les formulaires, le module a son propre test de cœur).

## Tests

- Kotlin : `RencontresTest` (7 : module par profil, JSON des deux lectures, états et tri, fuseau, corps et clé de réservation, annulation sans motif, intentions).
- Swift : `RencontresTests` (miroir).
