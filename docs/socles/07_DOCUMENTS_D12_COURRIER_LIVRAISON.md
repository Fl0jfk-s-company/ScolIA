# Socle 7, lot D12 (partie courrier) — routes du registre du courrier (2026-12-07)

Suite du lot D10 (service `ent-db/src/documents_courrier.rs`). Aucune migration. L'établissement et l'acteur viennent de la session ; les droits et la visibilité des courriers C3 sont vérifiés par `ent-db` (`documents.courrier.gerer`). Réponses sans cache (noms de correspondants).

| Route | Effet |
|---|---|
| `GET /documents/courrier?sens&suite&du&au&texte` | recherche dans le registre (200 lignes au plus) |
| `POST /documents/courrier/arrivees` | enregistrer un courrier arrivé (DCT-115) |
| `POST /documents/courrier/departs` | enregistrer un départ, recommandé compris (DCT-117, 118) |
| `GET /documents/courrier/mon` | mon courrier à traiter (tout le personnel) |
| `GET /documents/courrier/en-retard` | arrivées non traitées depuis plus de 8 jours (DCT-116) |
| `PUT /documents/courrier/{id}/affectation` | affecter à une personne et/ou un service |
| `POST /documents/courrier/{id}/suite` | traiter ou classer (DCT-116, 120) |
| `POST /documents/courrier/{id}/scan` | joindre le scan |
| `POST /documents/courrier/{id}/avis-reception` | joindre l'avis de réception d'un recommandé (DCT-118) |

Écran Leptos : lot suivant (PR séparée). Vérifié en local : `cargo check -p ent-api --tests` ; les neuf routes sont ajoutées à l'inventaire « aucune route sans session » et à l'inventaire de séparation.
