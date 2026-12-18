# Socle 18 (accords) : autorisations de la famille sur mobile, livraison

**Date :** 2026-12-12. **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** cœur Kotlin testé en local ; Compose rejoué par la CI Android ; Swift (cœur et SwiftUI) non exécuté ici, rejoué par la CI iOS cœur et la passe Mac ; **non validé sur appareil**.

Module **« Autorisations »** (`Module.AUTORISATIONS` / `.autorisations`), **famille** seulement. Il complète « Formulaires », qui renvoie les accords (autorisations) vers le web.

| Besoin | Réalisation |
|---|---|
| Voir mes accords par enfant | `GET /accords/mes` : texte, usages, ma décision et sa date, « à renouveler » ; pastille « n choix à faire » |
| Décider | `POST /accords/decider` (`objet_code`, `eleve_id`, un choix explicite par usage), **confirmation**, clé d'idempotence rejouée si l'issue est incertaine |
| Retirer | `POST /accords/retirer` (tout l'accord), **confirmation** |

## Règles
- Jamais d'accord par défaut : l'envoi n'est possible que si **chaque usage** a un choix et qu'au moins un choix change.
- Le décideur ne voit que **sa** décision (R-FC16). Le serveur juge qualité, version du texte et usages ; son message est affiché tel quel.
- Texte provisoire signalé. Rien en cache hors ligne. Rédaction des accords, usages et grilles de classe : web (D-003).
- Pas de nouvelle fixture dorée ni de ligne dans `routes.txt` (comme les formulaires).

## Tests
Kotlin `AutorisationsTest` (7), Swift `AutorisationsTests` (miroir).
