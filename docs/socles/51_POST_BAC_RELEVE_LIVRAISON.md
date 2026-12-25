# Socle 51 — relevé de notes post-bac (BTS et CPGE) : conception courte et livraison

## Pourquoi
L'audit des exports officiels (2026-12-19) a montré qu'aucun PDF de relevé de notes n'existait pour les étudiants de BTS et de CPGE. La conception PBA3 ne traite que l'attestation descriptive (D643-34) et la saisie de relevés officiels reçus ; ce n'est pas le même document.

## Conception (faits, puis choix)
- **Faits.** Les notes d'un BTS (CCF compris) sont des évaluations ordinaires ; celles d'une CPGE sont de deux sortes : évaluations ordinaires et notes de colle (`ent_cpge_colle_note`, en ajout seul avec versions).
- **Choix.** Un seul document par étudiant et par période de notes : moyennes par matière et détail des évaluations publiées (même moteur et mêmes droits que `releve_eleve_for_actor`), puis, s'il y en a, les colles de la période (dernière version de chaque note, colles `faite`, absences comptées à part et hors moyenne, moyenne en centièmes sans flottant).
- **Droits.** `postbac.credits`, l'étudiant, ou le titulaire d'un étudiant mineur à qui la rubrique « notes » est ouverte (D-342). Hors droit : « introuvable ».
- **Rien n'est stocké** : rendu déterministe relu à chaque demande ; pas de signature. Mention imprimée : ni diplôme, ni attestation, ni relevé officiel de jury.
- **Hors lot (non fait).** Écrans mobiles (Compose, SwiftUI : bouton « Relevé PDF » ; seuls les appels du noyau Android et iOS sont livrés), relevé annuel multi-périodes, version anglaise, dépôt au coffre (socle 7), intitulé de la formation (l'unité post-bac n'est pas liée à la classe dans le modèle actuel).

## Livré
`GET /postbac/eleves/{id}/releve-notes/{periode}/pdf` (serveur : `ent-db/src/postbac_releve.rs`, route dans `ent-api/src/postbac_bts.rs`).

## Web et mobile
Web : section « Relevés de notes » (un bouton PDF par période de notes) dans le dossier d'un candidat (« Crédits, attestations et bénéfices ») et sur « Mon BTS ». Un étudiant sans candidature BTS (CPGE) n'a pas encore d'entrée web. Mobile : appels `releveNotesPostbacPdf` du noyau Android (`ReleveNotesPostbac.kt`) et iOS (`ReleveNotesPostbac.swift`), non compilés ici (pas de SDK).

## État
Implémenté ; testé : 3 tests unitaires (moyenne au centième, PDF déterministe avec accents et colles, absence de section sans colle). **Non testé sur base** (mémoire insuffisante en local pour compiler `ent-db` avec la feature `labo`) : la requête des colles et les droits attendent la CI. Pas encore validé ni prêt pilote.
