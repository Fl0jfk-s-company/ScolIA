# Socle 49 — RH-W1 : « Mon espace salarié » (écran web, lecture seule)

**Livré :** page `/web/rh/mon-espace` (entrée « Mon espace salarié » pour tout le personnel). Trois sections indépendantes : mon dossier (pièces déposées, à fournir, à renouveler), mes contrats (type, état, période, quotité effective, essai, avenants), mes compteurs (congés, repos, heures). Client `ent-web-api/src/paie_rh.rs` sur `GET /rh/mon-dossier`, `/rh/mes-contrats`, `/rh/compteurs/moi` (routes de la PR 464).

**Choix :** aucune rémunération, aucun NIR ni IBAN n'est lu ni affiché ; un agent sans fiche de salarié (404) voit un message, pas une erreur ; chaque section a son chargement et sa reprise.

**Tests :** libellés, quotité, durée, soldes et résumé de dossier (`modele.rs`) ; entrée de navigation visible du personnel, absente des familles et élèves.

**Hors lot :** contester une variable, entretiens et formations (RH3b, RH4b non versés), poser un congé, bulletins (RH-W4), écrans RH-W2, W3, W5, W6.
