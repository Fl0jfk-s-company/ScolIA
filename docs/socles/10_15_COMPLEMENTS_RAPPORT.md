# Compléments des socles 10 (emploi du temps) et 15 (absences du personnel)

Manques relevés par la vérification du 29 décembre 2026, vérifiés dans le code puis comblés.

## Fait

| Fiche | Manque | Ce qui existe maintenant |
|---|---|---|
| 10/T3 | Aucun écran pour modifier une séance | Web `/web/edt/seances` : déplacer, changer de salle ou d'horaire, ajouter, fusionner, remplacer, annuler, lever une modification, corriger le passé. La vue de la semaine montre les heures changées et les séances ajoutées (défaut corrigé). |
| 10/T12 | Un professeur ne pouvait déposer aucune demande | Dépôt depuis un de ses cours : web, Android, iOS. |
| 10/T13 | Personne n'était averti d'une demande | Avis au collègue, à l'adjoint et au demandeur. |
| 10/T8b, T1 | Ni verrou, ni échange, ni annuler | Atelier : verrouiller un cours ou tout, ne laisser libre qu'une classe avant recalcul (EDT-128), échanger deux cours, annuler et rétablir les retouches. |
| 15/A4, A12 | Le remplaçant n'était jamais averti | Avis de sollicitation, désignation, réponse, expiration et annulation ; écran « Mes remplacements de cours » sur Android et iOS. |
| 15/A7 | Pas d'export au rectorat | File « Rectorat » : liste, export CSV (nature codée seulement), marquage, bordereau du jour. |
| 15/A1 | L'agent n'apprenait pas la décision | Avis à la prise en compte, au refus, à la demande de précision et à l'annulation, sans nature ni motif. |

## Limites

- Annuler et rétablir ne valent que tant que la page de l'atelier reste ouverte ; le retrait et l'ajout d'un cours ne sont pas annulables.
- Rectorat : pas de compteurs annuels à plafond par nature (ABP-291).
- iOS : écrit sans compilation possible (pas de chaîne Swift dans l'environnement ni dans la CI).
- Restent ouverts : réactions automatiques (T2), écrans T4, suppléance (A5), gels et purge (A2), présence (A3).
