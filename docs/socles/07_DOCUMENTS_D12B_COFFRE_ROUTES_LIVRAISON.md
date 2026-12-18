# Socle 7, lot D12b — routes HTTP du coffre de documents (2026-12-11)

Suite des lots D4 (service `ent-db/src/documents_coffre.rs`, « pas de routes HTTP, écrans : D12 ») et D12 (routes du courrier). **Aucune migration.** L'établissement et l'acteur viennent de la session, jamais du corps ; aucune règle dans la route : `ent-db` relit à chaque appel le lien avec autorité parentale, la sensibilité, l'état du document. Un document qui n'est pas le sien, retiré, annulé ou que le droit du jour n'ouvre plus répond « introuvable » (aucun indice). Réponses JSON sans cache ; fichiers en pièce jointe, `no-store`, `nosniff`.

| Route | Effet | Qui (le serveur reste juge) |
|---|---|---|
| `GET /documents/coffre?eleve_id&pour_moi&annee&famille` | le coffre de la personne connectée (famille par enfant et « pour moi », élève, agent « Mes documents ») | toute personne connectée, droit relu au jour |
| `GET /documents/coffre/{mise_a_disposition_id}/fichier` | ouvre un document du coffre (PDF) : lecture tracée selon la sensibilité, **accusé de première ouverture posé une seule fois** | titulaire |
| `GET /documents/coffre/export?…` | archive ZIP du coffre (PDF + `index.csv`), bornée (500 documents, 200 Mio), journalisée ; en-tête `x-ent-nb-documents` | titulaire |
| `GET /documents/{id}/accuses` | qui a reçu, ouvert, vu retirer (DCT-91) | `documents.registre.lire` et lecture du domaine |
| `GET /documents/non-ouverts?famille&avant` | documents non ouverts d'une famille de natures, avant un instant | `documents.registre.lire` |
| `POST /documents/{id}/mises-a-disposition` (201) | mettre à disposition d'une personne, d'un élève ou d'un agent (`{"destinataire":{"type":"eleve","id":…}}`) | `documents.emettre` |
| `POST /documents/mises-a-disposition/{id}/retrait` | retirer, motif obligatoire (3 à 500 caractères) ; réponse `ouvert_avant` | `documents.classer` |
| `POST /documents/mises-a-disposition/{id}/rendre` (201) | rendre (nouvelle mise à disposition sur copie de l'exemplaire), motif obligatoire | `documents.classer` |

Code : `ent-types::documents_coffre` (types partagés avec le futur écran), `ent-api/src/documents_coffre.rs`. Les huit routes sont ajoutées à l'inventaire « aucune route sans session » (`tests_internat.rs`).

## Tests
- `documents_coffre.rs` : lecture du destinataire écrit par le web (type inconnu refusé), filtre vide et famille blanche, fichier en pièce jointe (nom assaini, sans cache, `nosniff`).
- L'inventaire des routes sans session couvre les huit routes. Les règles métier du coffre (parents séparés, lien suspendu, majorité, accusé unique, export) restent éprouvées par `tests_documents_d4` d'`ent-db`.
- Vérifié en local : `cargo check -p ent-api --tests`. **CI : voir la PR.**

## Reste
Écrans Leptos du coffre (« Mes documents », accusés, mises à disposition), parcours HTTP contre le vrai backend (famille, deux titulaires séparés, 404 pour un tiers), export asynchrone avec lien unique (aujourd'hui synchrone).
