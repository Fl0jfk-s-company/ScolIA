# Socle 5 (structure) : mes classes et calendrier sur mobile, livraison

**Date :** 2026-12-11. **Conception :** `05_STRUCTURE.md` (« Mobile (socle 11) : calendrier personnel, mes cours et mes groupes en lecture ; aucune gestion de structure sur mobile »). **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** implémenté et testé (cœurs et écrans Compose) ; SwiftUI non compilé par la CI Linux ; **non validé sur appareil, pas prêt pilote**.

## Ce qui est livré (Android Kotlin et iOS Swift, miroirs)

Module **« Mes classes »** (`Module.MES_CLASSES` / `.mesClasses`), proposé au personnel qui enseigne (portée « mes classes » ou « mes groupes »).

| Besoin | Réalisation |
|---|---|
| Mes cours et mes groupes | `GET /referentiel/mes-enseignements?jour=` : libellé prêt à afficher (« Allemand · 4B-ALL (groupe) »), classe entière ou groupe, effectif borné à la portée, mention « professeur principal » ; libellé reconstruit s'il est vide |
| Fermetures à venir | `GET /referentiel/calendrier?du=&au=` sur 120 jours : vacances, jours fériés, fermetures, journées banalisées ; les jours consécutifs de même nature et libellé sont regroupés (« du 19/12/2026 au 03/01/2027 ») |

## Règles

- Lecture seule, aucune gestion de structure (D-003).
- Le serveur reste juge : le calendrier exige le droit de lire le référentiel ; un refus (403) replie la section en « Calendrier non disponible », sans erreur.
- Un jour mal formé du calendrier est ignoré ; une valeur de nature inconnue est rendue telle quelle.

## Tests

- Kotlin : `StructureMobileTest` (4 : JSON des deux routes, regroupement, libellés, module par profil), `StructureMobileComposeTest` (affichage et repli sur 403). Le cœur passe en local ; Compose tourne en CI Android.
- Swift : `StructureMobileTests` et `CapacitesTests` (miroirs).

## Limites

- Le calendrier est celui de l'établissement (tous sites) ; le filtre par site de l'agent et la notification de fermeture exceptionnelle relèvent du socle 8 (push) et ne sont pas portés ici.
- Non validé sur appareil.
