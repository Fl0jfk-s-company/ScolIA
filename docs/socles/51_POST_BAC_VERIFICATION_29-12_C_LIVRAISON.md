# Socle 51, post-bac et apprentissage : manques de la vérification du 29-12 (lettre C)

Code non compilé ni exécuté par ce fil. Migrations 8118 à 8121. Rien n'est envoyé par ScolIA à un employeur, à une entreprise ou à SOLTéA.

## Fait
- PBA4 : note de colle reliée à une évaluation (moyenne des colles reportée).
- PBA5 : dépôt d'une pièce CROUS par l'étudiant ou le gestionnaire, téléchargement, preuve d'envoi de la liste.
- PBA6 : attestation de l'employeur par son lien ; heures à distance (fermées par défaut) comptées dans les heures réalisées ; récapitulatif aux titulaires d'un apprenti mineur (activé par défaut) ; exclusion (motif non transmis par défaut) ; fermeture du centre (minutes manquées non imputées).
- PBA7 : signature des titulaires d'un mineur (compte ou papier) ; accompagnement ouvert à la rupture (15 jours) ; avis de fin d'essai à J-10 (passage quotidien).
- PBA10 : avis d'échéance de dérogation à 30 jours puis à l'échéance (passage quotidien).
- PBA12 : rappel SOLTéA (date réglable, 1er avril à défaut) ; publipostage CSV des entreprises sans donnée d'apprenant ; lettre de remerciement PDF.

## Non fait
- Import des admis Parcoursup (PBA4) : format officiel non disponible.
- La signature des titulaires ne bloque pas le passage du contrat à l'étape « signé » ; ce n'est pas une signature électronique qualifiée.
- Heures à distance : l'enseignant y a droit côté serveur, mais le seul écran est celui du financement du CFA (coordination).
- Pas d'essai automatique pour PBA4, pour la pièce CROUS, pour l'attestation, la signature et l'accompagnement.

## Essais ajoutés
`taxe_remerciement_apres_reception_publipostage_et_rappel`, `cfa_reglage_employeur_et_fermeture_sans_contrat` (`tests_postbac_manques_c.rs`).

## Vérification après assemblage (29/12)

Les mentions « non compilé » ci-dessus datent de la rédaction. Ensuite, serveur, API et web (`ssr`) compilés ; essais ciblés de la base et essais de séparation et de contrat de l’API verts sur base locale neuve. Non vérifié : essais unitaires de `ent-api` et du web (mémoire), compilation `hydrate` (wasm), Android, iOS, navigateur.
