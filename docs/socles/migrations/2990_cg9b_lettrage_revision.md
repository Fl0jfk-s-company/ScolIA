
### Socle 48, lot CG9b (2026-12-12)
**2990** `cg9b_lettrage_revision` (lots de lettrage `ent_cg_lettrage` et leurs lignes en ajout seul, code jamais réutilisé, délettrage motivé une seule fois ; import de la balance du cabinet `ent_cg_balance_cabinet` et ses lignes immuables, justifications d'écart remplaçables, annulation motivée ; statut de revue par compte `ent_cg_revision_compte`, préparé puis revu par une autre personne). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : +7 tables, déclarées au registre des données. Aucune action ajoutée à la liste fermée du journal des gestes (les tables portent leur auteur et leur date). Additive et rejouable.
### Socle 48, lot CG19 (2026-12-12)
**2991** `cg19_reglementation` (`ent_cg_parametre` : seuils, taux, références de texte et formats datés avec leur source, en ajout seul, une valeur passée ne se réécrit pas ; `ent_cg_note_version` : notes de version réglementaire en ajout seul). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : +2, déclarées au registre des données. Aucune action ajoutée à la liste fermée du journal des gestes. Additive et rejouable.

## Corrections de la contre-revue (22 décembre)

Un compte revu dont le solde change repasse « à revoir » et se vise de nouveau ; l'ancien visa est gardé dans
`ent_cg_revision_visa` (ajout seul). Le lettrage automatique ignore les lignes des exercices clos.
