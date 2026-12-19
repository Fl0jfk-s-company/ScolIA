# Socle 45 — CDI sur mobile : livraison (lot BIB3, côté appli)

Module `CDI` (Android Kotlin/Compose et iOS SwiftUI), sur le registre de modules, ordre d'affichage 185, **sans route
serveur neuve** : il consomme les routes de `ent-api/src/cdi.rs` (BIB3).

| Profil | Ce que montre l'écran | Routes |
|---|---|---|
| Élève | mes prêts (prolonger), mes réservations (annuler), recherche au catalogue (réserver quand tout est sorti) | `GET /cdi/moi/prets`, `POST /cdi/moi/prets/{id}/prolongation`, `POST /cdi/moi/reservations`, `POST /cdi/moi/reservations/{id}/annulation`, `GET /cdi/notices` |
| Famille | pour chaque enfant : nombre de prêts en cours, en retard, prochaine échéance, **jamais un titre** (R-CDI3) | `GET /cdi/enfants/{id}/prets` |

- Le serveur décide de tout (maximum de prêts, retards, file de réservation) ; un refus se lit tel quel.
- Écritures avec clé d'idempotence liée à l'intention (rejouable après une coupure sans doublon).
- Le comptoir (prêt, retour, carte), le catalogage et les séries de classe restent sur le web (D-003).
- Rien n'est gardé hors ligne (préfixe `/cdi/`).
- Contrat : `contrat/mobile/routes.d/cdi.txt`, fixtures `contrat/mobile/cdi/`, test `ContratModule` sur les deux plateformes.

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écran Compose et tout le Swift (CI Android et Mac).
**Non couvert (suite possible) :** prêts du personnel, avis « ta réservation est disponible » (notifications, MB9).
