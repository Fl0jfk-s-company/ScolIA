# Socle 38 — Oraux sur mobile et raccords famille (livraison)

## Fait
- **Mobile (Android et iOS)** : section « Oraux » dans le module Examens de la famille. Elle lit `GET /examens/oral/mes-passages` (EX10) : créneau (heure de Paris), jury, état (planifié, passé, absent). Lecture seule, **aucune note ni question tirée** (R-EX27). Le serveur ne renvoie pas l'élève : la mention le dit à l'écran.
- **Web** : la page « Mes convocations » renvoie vers « Mes certifications » et « Cérémonie de remise » (pages existantes sans entrée de menu), sans toucher au menu.
- Tests : un test Android (`ExamensTest`) et son miroir iOS.

## Vérifié
Tests Android `:core:test` (ExamensTest) verts ; clippy `-D warnings` sur ent-web-app. Non compilés ici : écran Compose et tout le code iOS (CI).

## Reste (honnêtement)
Mobile « mes résultats » (dépend de la PR 630, EX13) ; erratum reçu en salle (EXA-422) sans route serveur ; émargement hors ligne.
