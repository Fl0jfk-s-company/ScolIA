# Socle 50, premier degré : manques de la vérification du 29-12 (lettre C)

Code non compilé ni exécuté par ce fil (la compilation est faite par la session principale). Migrations 8115 à 8117.

## Fait
- E50-0 : le directeur d'école qui est aussi professeur vise et rouvre le cahier journal et le livret de son école ; il voit les classes de son école.
- E50-1 : jours d'école datés ; élève en sortie scolaire pré-rempli présent ; absence annoncée par la famille pré-remplie ; départ en cours de demi-journée affiché ; lecture famille des appels (web, Android, iOS) avec déclaration d'absence.
- E50-2 : PDF du cahier journal d'une période (inspection).
- E50-4 : niveau de chaque élève en classe multi-niveaux, repris dans l'export (format `scolia-onde-2`) et les effectifs par niveau.
- E50-6 : jours de cantine et de périscolaire dans les listes communiquées à la commune (cases à cocher).

## Constat
Les absences du primaire étaient déjà exposées au registre d'assiduité et aux avis aux familles (`ecole_famille.rs`).

## Essais ajoutés
`le_directeur_professeur_vise_le_cahier_de_son_ecole`, `absence_annoncee_pre_remplie_jours_dates_et_lecture_famille` ; essai de domaine de `ecole_commune` étendu.

## Vérification après assemblage (29/12)

Les mentions « non compilé » ci-dessus datent de la rédaction. Ensuite, serveur, API et web (`ssr`) compilés ; essais ciblés de la base et essais de séparation et de contrat de l’API verts sur base locale neuve. Non vérifié : essais unitaires de `ent-api` et du web (mémoire), compilation `hydrate` (wasm), Android, iOS, navigateur.
