# Socle 12, lot AS11a : absences injustifiées des boursiers (retenue de bourse)

Aucune migration. Réf. : `12_ASSIDUITE.md` RA-28, R-AS31, AS-187 ; jeu d'or CA-68 (seize jours injustifiés au deuxième trimestre).

## Ce que le lot fait

- **Décompte en jours** (`ent-db/src/assiduite_as11.rs`) : depuis la rentrée (1er août), les demi-journées injustifiées et comptées du décompte AS4 (`ent_asd_demi_journee`) sont regroupées : deux demi-journées font un jour, une demi-journée restante est dite à part. Le seuil de la retenue (R531-31, D531-12) est **plus de quinze jours**, soit la 31ᵉ demi-journée injustifiée.
- **Franchissement** : le lot donne la date de la 31ᵉ demi-journée et le **trimestre** où elle tombe (la retenue est imputée à ce trimestre), les jours au-delà de quinze, et les demi-journées de chaque trimestre. **ScolIA ne calcule aucune somme** : la retenue (1/270 par jour) et sa décision restent au chef d'établissement (ou au DASEN pour le privé).
- **Export des boursiers** : seuls les élèves dont la bourse est **accordée** pour la campagne de l'année (`brs_dossier`, socle 26) figurent ; option « seulement ceux qui ont franchi le seuil » ; sortie JSON et CSV (UTF-8 avec BOM, `;`, cellule neutralisée contre l'injection de formule, `no-store`).
- **Droit** : `bourses.gerer` (direction, intendance) ; refusé à la CPE, au professeur et à la famille (AS11 : aucun export par un professeur).

## Routes

`GET /assiduite/eleves/{id}/jours-injustifies?annee=&jusqu_au=`, `GET /assiduite/export/bourses?annee=&jusqu_au=&depassement=`, `GET /assiduite/export/bourses.csv` (mêmes paramètres).

## Écran

Web `/web/assiduite/boursiers` (lien depuis l'accueil Assiduité) : liste, case « seuil franchi seulement », export CSV.

## Limites assumées

- **Trimestres** : repère fixe (août à novembre, décembre à février, mars à juillet), pas le calendrier de l'établissement (socle 5). À remplacer quand le calendrier de trimestres sera lu.
- Pas encore : liste des étudiants boursiers du CROUS (RA-29, AS-188 : justificatif demandé avant, moins d'un mois exclu), registre d'appel, bulletin, statistiques, rapport au conseil d'administration (autres exports d'AS11) ; pas d'export mobile (D-003 : web).
- Le décompte reflète l'état courant des demi-journées ; un mois arrêté et ses rectifications (AS4) ne sont pas distingués ici.

## Tests

Unitaires : trimestres, bornes d'année, jeu d'or du franchissement, CSV. Base (CI) : `tests_assiduite_as11.rs` (droits, validation de l'année et de l'élève, seuil, export réservé aux boursiers accordés).
