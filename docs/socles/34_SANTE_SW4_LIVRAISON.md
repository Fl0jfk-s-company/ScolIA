# Socle 34 santé, écrans SW4 « inaptitudes à l'EPS » : livraison (2026-12-07)

Serveur : lot S4 (`34_SANTE_S4_LIVRAISON.md`, migration 6415), inchangé. Écran : `/web/sante/inaptitudes`.

## Ce que fait l'écran
- **Liste de l'année** (cercle de soins ; direction sans les incapacités) : en cours, à venir, terminées ou levées ; badges « À régulariser par un certificat » (reprise d'une dispense de la vie scolaire), avis du médecin demandé ou donné.
- **Enregistrer un certificat** (cercle) : élève, nature (totale ou partielle), incapacités d'une **liste fermée** de 12 (jamais de diagnostic ni de texte libre), dates, remise facultative (au plus sept jours avant). Contrôles d'aide avant envoi (partielle = au moins une incapacité, totale = aucune, fin ≤ fin d'année scolaire, remise non future) ; le serveur reste juge. Le résultat dit la **période passée écartée** (D312-4) et l'**avis demandé** au-delà de trois mois (R312-3) ; l'écran prévient avant l'envoi.
- **Remplacer** une inaptitude (nouveau certificat : l'ancienne est levée) et **lever** (confirmation, datée, une fois).
- **Avis du médecin** : file `GET /sante/inaptitudes/avis`, « Donner mon avis » une fois ; la section n'existe pas pour qui n'est pas le médecin (403).
- **Un élève** : recherche puis lecture (`GET /sante/eleves/{id}/inaptitudes`) pour le professeur d'EPS ; un refus ou un élève protégé donne le même message neutre.

## Choix
- Types lus en JSON dans `ent-web-api` (`sante_inaptitudes.rs`), comme le registre de l'infirmerie : les DTO de S4 vivent dans `ent-db`.
- Pas de règle métier dans l'écran : qui lit quoi, non-rétroactivité, chevauchement, avis sont décidés par le serveur ; la liste fermée d'incapacités est copiée et testée sans nom de maladie.
- Entrée de menu « Inaptitudes à l'EPS » pour qui lit ou saisit la santé, gère l'accompagnement ou lit les aménagements (professeurs).

## Tests
Modèle d'écran natif (14 tests : saisie, dates, remplacement, regroupement, lecteurs, phrase de lecteur d'écran). Format, Clippy `-D warnings` (SSR et wasm32) et tests unitaires verts en local. Non fait ici : tests contre le vrai backend et parcours navigateur (CI et passes ultérieures).
