# Socle 49 (paie) — livraison du lot RH-S1 : l'espace du salarié (mobile et serveur), en lecture

Aucune migration, aucune table, aucun droit nouveau. Dépôt `ent-db/src/paie_moi.rs`, types `ent-types/src/paie_moi.rs`, routes `ent-api/src/paie_moi.rs`, 2 tests sur base (`tests_paie_moi.rs`) + 2 tests purs, fixtures `contrat/mobile/paie_moi/` (vérifiées par un test d'`ent-types`).

**Routes** (session seule, jamais d'identifiant dans l'URL ni dans le corps ; réponses jamais mises en cache) :
- `GET /rh/moi/echeances` : mes échéances ouvertes (fin d'essai, fin de CDD, visite, entretien de parcours, bilan à huit ans, titre de séjour), triées par date, avec le niveau (`depassee`, `aujourdhui`, `proche` à 30 jours, `lointaine`). **Pas** les échéances de l'employeur (DPAE, signalement DSN, DSN mensuelle), pas de preuve, pas d'identifiant.
- `GET /rh/moi/visites` : mes visites (motif, état, dates), **jamais l'avis** (R-RH6). Une visite annulée n'apparaît pas.
- Quelqu'un qui n'a pas de dossier RH reçoit « introuvable » (aucun indice).

**Mobile** : Android (`PaieMoi.kt`, `MonEspaceRh.kt`, section de « Mon compte » pour le personnel) et iOS (`PaieMoi.swift`, `MonEspaceRh.swift`, lien dans « Mon compte » pour le personnel). Même texte que le web. Quelqu'un sans dossier RH ne voit rien (Android) ou un message neutre (iOS).

## Hors lot (honnête)
- **Bulletins de paie** : aucun bulletin n'existe encore (persistance du calcul et dépôt au coffre = lots suivants de RH12 et RH16). Les bulletins se liront dans le coffre de documents du socle 7 (`GET /documents/coffre`) une fois déposés ; rien ici n'en simule.
- Vérifications : le cœur Android est testé (`:core:test`) ; l'application Compose (`:app`) et le code Swift **n'ont pas pu être compilés** dans l'environnement de développement (pas de SDK Android ni de chaîne Swift) : la CI mobile fait foi.
- Niveau « proche » : 30 jours pour toutes les natures (le tableau des gestionnaires utilise un préavis par nature).
