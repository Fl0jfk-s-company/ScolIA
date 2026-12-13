# Socle 7 (documents) : coffre de documents de la famille sur mobile, livraison

**Date :** 2026-12-12. **Migration :** aucune ; **aucune route serveur ajoutée**. **Statut :** cœur Kotlin testé en local ; Compose rejoué par la CI Android ; Swift non exécuté ici (CI iOS cœur, passe Mac) ; **non validé sur appareil**. Lot MB8c (MQ-199).

Module **« Documents »** (`Module.DOCUMENTS` / `.documents`), **famille** seulement.

| Besoin | Réalisation |
|---|---|
| Voir les documents reçus (bulletins, contrats, attestations) | `GET /documents/coffre` : titre, numéro, enfant concerné, date, pastille « n documents à ouvrir » |
| Lire un document | `GET /documents/coffre/{mise_a_disposition_id}/fichier` : PDF affiché **dans l'appli** (Android : `PdfRenderer` en mémoire, fichier temporaire du cache privé supprimé aussitôt ; iOS : `PDFKit` sur des données en mémoire) |

## Socle technique ajouté : téléchargement binaire
- Kotlin : `RequeteHttp.binaire`, `ReponseHttp.octets`, `ApiClient.getOctets` (interne), plafond de 25 Mo dans `TransportHttps`. Constructeurs `@JvmOverloads` : appels existants inchangés.
- Swift : aucun changement du client (le transport rend déjà des `Data`).

## Règles
- **L'ouverture pose l'accusé de première ouverture** côté serveur : jamais de préchargement, seulement sur un geste ; la liste le rappelle.
- Contenu vérifié (`%PDF-`) avant affichage ; sinon renvoi vers le site. Aucun partage, aucune copie durable, rien en cache hors ligne ; capture d'écran déjà bloquée (FLAG_SECURE, masque iOS).
- Le serveur relit le droit à chaque ouverture ; « introuvable » est affiché sans indice. Signature, dépôt de pièces et export : web.

## Tests
Kotlin `CoffreDocumentsTest` (5), Swift `CoffreDocumentsTests` (miroir).
