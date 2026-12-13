# Socle 12, lot AS11b : registre d'appel, absences d'une période, employeur, statistiques

Aucune migration (tout se lit dans les tables des lots précédents). Réf. : `12_ASSIDUITE.md` §13.7, §17.9, §17.10 ; RA-01, RA-20, RA-31, R-AS27 ; AS-189 à AS-193.

## Ce que fait le lot (`ent-db/src/assiduite_as11b.rs`)

| Besoin | Qui | Route |
|---|---|---|
| **Registre d'appel** d'une classe, 31 jours au plus : chaque appel, chaque ligne, **sans motif ni texte libre** (AS-193, RA-01) | consultation : vie scolaire, direction, secrétariat (`assiduite.suivre`) | `GET /assiduite/registre?classe&du&au` |
| Export CSV du registre | direction, secrétariat (`exports.officiels`), jamais le professeur ni la vie scolaire seule (D-022) | `GET /assiduite/registre.csv` |
| **`absences_periode`** d'un élève (port du bulletin, socle 23, AS-192) : demi-journées comptées, dont non justifiées, retards et minutes | `assiduite.suivre` ou `exports.officiels` | `GET /assiduite/eleves/{id}/absences-periode?du&au` |
| `absences_periode` de toute une classe (un bulletin par élève, 500 au plus) | idem | `GET /assiduite/classes/absences-periode?classe&du&au` |
| **Absences d'un apprenti pour son employeur** (AS-189, RA-31) : demi-journées (justifiée ou non, jamais le motif) et retards, d'un élève **sous contrat d'apprentissage** | direction, secrétariat (`exports.officiels`) | `GET /assiduite/eleves/{id}/export-employeur.csv?du&au` |
| **Statistiques et rapport au CA** (AS-190, AS-191, RA-20) : par classe, par niveau, par jour de la semaine et moment | `assiduite.suivre` | `GET /assiduite/statistiques?du&au` |

## Règles

- **R-AS27** : les statistiques ne contiennent **aucun nom** (élève ni professeur), seulement des classes, des niveaux et des nombres ; un test le vérifie sur le JSON rendu.
- **Taux d'absentéisme** = demi-journées d'absence comptées ÷ (effectif × demi-journées de classe observées). Une demi-journée de classe est une demi-journée (avant ou après 12 h) où au moins un appel de la classe a été **validé**. Sans appel validé, le taux n'est pas calculé (jamais un faux zéro). Le niveau est lu dans le libellé de la classe (« 4B » → 4, « 2nde 3 » → 2nde, « Tle S » → Tle).
- **Période** : 31 jours au plus pour le registre, 366 pour le reste. Les exports CSV neutralisent les formules de tableur (`= + - @`), comme celui du signalement.
- **Employeur** : l'élève doit avoir un contrat d'apprentissage (socle 51) ; sinon la demande est refusée. L'employeur ne se connecte pas à ce fichier : la direction le lui transmet. Le lien employeur du socle 51 ne montre toujours aucune absence.
- La liste **CROUS** des étudiants boursiers (AS-188) est celle du socle 51 (lot PBA5) : elle n'est pas refaite ici.

## Écrans

- Web : `/web/assiduite/registre` (registre, export CSV, export pour l'employeur d'un apprenti) et `/web/assiduite/statistiques` (tuiles, tableaux par niveau, classe et jour), liés depuis l'accueil Assiduité. Ce sont des travaux de bureau : pas d'écran mobile (D-003).

## Limites assumées

- Pas de trace d'export dédiée : le socle 9 n'a pas encore sa table `ent_export_trace`. L'export reste réservé à `exports.officiels` ; la trace viendra avec lui.
- Pas d'export PDF du registre ni du rapport (l'impression du navigateur suffit pour l'instant).
- Le bulletin (socle 23) n'appelle pas encore `absences_periode` : le port est prêt et testé, le branchement est du ressort du socle 23.
- Le registre n'est pas encore archivé à part (dix ans, RA-34) : il se lit dans les appels conservés.

## Tests

Unitaires : niveau d'une classe, taux sans base, cumul par niveau, périodes bornées, CSV (formules neutralisées, aucun motif). Base (CI) : `tests_assiduite_as11b.rs` (droits : professeur, famille, vie scolaire sans export ; registre d'un appel validé ; `absences_periode` ; statistiques sans nom et avec taux ; employeur refusé hors contrat). Web : libellés du registre, taux, rentrée, adresses d'export.
