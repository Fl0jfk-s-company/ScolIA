# Socle 7 (documents) — « Mon courrier » sur mobile (Android et iOS)

Niveau : **implémenté**, cœurs Kotlin et Swift avec tests (le noyau Kotlin est rejoué ici ; Swift et les écrans Compose / SwiftUI ne sont pas compilés dans le conteneur de rédaction : CI Android et iOS). Rien validé sur appareil.

## Ce que le personnel du courrier fait depuis son téléphone
- **Mon courrier** (`GET /documents/courrier/mon`) : les courriers arrivés qui me sont affectés et encore « à traiter ».
- **Marquer traité / Classer** (`POST /documents/courrier/{id}/suite`, corps `{"suite":"traite"|"classe"}`) : après confirmation ; un courrier n'avance jamais en arrière (« à traiter » seulement se change). Clé d'idempotence par intention (courrier + suite) : une coupure ne donne pas un double geste.
- **En retard dans l'établissement** (`GET /documents/courrier/en-retard`) : lecture, sous le droit `documents.courrier.gerer` ; un refus du serveur masque simplement la section.

## Sécurité
- Module affiché au seul personnel ayant le droit `documents.courrier.gerer` (le seul droit d'action du registre) ; le serveur reste juge (affectation, courriers C3 réservés à la direction et à la personne affectée).
- Les noms de correspondants ne sont jamais gardés hors ligne ; écran masqué en capture (iOS).

## Reste sur le web
Enregistrer une arrivée ou un départ, affecter, joindre un scan, avis de réception, recherche.
**Limite assumée** : un agent sans `documents.courrier.gerer` à qui un courrier est affecté ne voit pas le module (aucun droit d'action ne le désigne côté applis) ; à rouvrir si le serveur expose un droit « courrier.recevoir ».

## Contrat
`contrat/mobile/routes.d/courrier_personnel.txt` ; fixtures `contrat/mobile/courrier_personnel/` produites par le test `tests_contrat_mobile` d'`ent-types/src/documents_courrier.rs` (`ENT_ECRIRE_FIXTURES=1` les réécrit) et décodées par les deux cœurs (`ContratModule`). Ordre d'affichage 240.
