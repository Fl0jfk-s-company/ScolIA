# Socle 20 (cahier de textes) : fin de séance du professeur sur mobile, livraison

**Date :** 2026-12-12. **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** cœur Kotlin testé en local ; Compose rejoué par la CI Android ; Swift (cœur et SwiftUI) non exécuté ici, rejoué par la CI iOS cœur et la passe Mac ; **non validé sur appareil**. Lot MB6b du plan mobile (MQ-111).

Module **« Fin de séance »** (`Module.FIN_SEANCE` / `.finSeance`), **professeur** (droit `cahier.ecrire` et portée « mes classes / mes groupes »).

| Besoin | Réalisation |
|---|---|
| Voir mes séances du jour (et la veille, le lendemain) | `GET /cahier/seances?du=&au=` ; pastille « n séances à renseigner » ; séance annulée grisée |
| Dire ce qui a été fait en classe | `PUT /cahier/seances/{id}/contenu` (contenu, ressources), **confirmation**, clé d'idempotence rejouée si l'issue est incertaine |
| Donner le travail | `POST /cahier/travaux` rattaché à la séance (cible et matière déduites), types « À faire » et « Contrôle annoncé », durée facultative, **confirmation** ; message de charge de la classe à l'échéance (alerte de surcharge du serveur) |

## Règles
- Contrôles avant envoi identiques à ceux du serveur : plafonds (contenu 8000, ressources 4000, titre 200, consigne 8000), durée 1 à 600 min, échéance ni passée ni antérieure à la séance. Le serveur reste la référence et son message est affiché tel quel.
- Travail **à rendre en ligne** (date limite, formats), pièces jointes, variantes, visa : web.
- Rien en cache hors ligne (le cahier touche aux aménagements des élèves).
- Seul ajout à un fichier commun : `ApiClient.put` (Kotlin), même contrat que `post`. Côté Swift, `envoyer` est déjà accessible.
- Pas de nouvelle fixture dorée ni de ligne dans `routes.txt` (comme les formulaires et les autorisations).

## Tests
Kotlin `FinSeanceTest` (8), Swift `FinSeanceTests` (miroir).
