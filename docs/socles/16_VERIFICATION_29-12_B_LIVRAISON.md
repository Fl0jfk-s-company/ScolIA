# Socle 16 — vérification du 29-12, lot B : livraison

État : implémenté, **non compilé ni testé** (la compilation est faite par la session principale). Migrations 8610 et 8611.

## Fait
- **M7** : mot de la famille à l'établissement (MSG-121) sur web, Android et iOS ; carte « document » jointe par le personnel (web), ouverte sur web, Android et iOS.
- **M8** (128, 129) : écriture discrète d'un élève vers la vie scolaire, l'infirmerie, le psychologue ou l'assistante sociale (serveur, web, Android, iOS) ; charte versionnée, publiée par la direction et acceptée par chacun (serveur, web, Android, iOS). La charte est demandée, elle ne bloque pas l'envoi.
- **M11** : destruction physique d'un lot d'élimination visé ; export des échanges d'un tiers par la direction, avec motif tracé ; rectification et effacement d'un message (refusés si le fil est gelé ou signalé, ou si le mot est signé) ; clôture des fils d'un élève parti (automatique et à la demande).
- **M12** : flux en SSE pour le web ; sur mobile, relevé par attente longue tant que l'écran est ouvert, brouillon chiffré gardé 24 h, dictée sur l'appareil.
- **M13** : résumé d'une boîte, tri, proposition de carte et détection de consignes adressées à un assistant, par règles fixes, sans modèle de langage.

## Non fait, et pourquoi
- Analyse par un modèle de langage (M13) : attend l'étude juridique (Q-EV8).
- SSE sur mobile : l'attente longue suffit tant que l'appli est au premier plan.
- Sur mobile : joindre un document, résumé de boîte, analyse d'un fil et gestes de conservation restent sur le web (tâches de bureau).
- Sur mobile, l'écriture discrète est placée dans « Parler à quelqu'un » : elle disparaît si l'établissement coupe ce module (le web la garde sur sa page propre).

## Essais ajoutés
- `ent-db/src/tests_messagerie_complements.rs` (5 essais), `ent-db/src/msg_m13.rs` (2 essais unitaires).
- Android `MessagerieComplementsTest.kt`, iOS `MessagerieComplementsTests.swift`.
