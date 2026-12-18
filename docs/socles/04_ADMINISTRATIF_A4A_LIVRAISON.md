# Socle 4, lot A4a — qualité juridique du lien et décisions sur l'autorité (livraison)

Statut : **implémenté, testé en intégration (Postgres local)** ; pas encore validé en CI, pas prêt pilote. Références : `04_ADMINISTRATIF.md` §8.6, ADM-32, ADM-35.

## Ce que le lot fait
* **Qualité du lien** (`ent_eleve_lien.qualite`, migration 4002) : titulaire conjoint, titulaire exclusif, sans autorité, autorité retirée, tuteur, délégataire, service gardien, tiers digne de confiance, représentant de l'élève majeur, aucune. `NULL` = non qualifiée, déduite de `autorite_parentale` : aucun lien existant ne change.
* **Décision** `POST /dossier/liens/{id}/decision-autorite` (`liens.juridique.gerer`) : qualité, date d'effet (jamais future, jamais avant le début du lien), référence de pièce **obligatoire** pour exclusif, retirée, tuteur, délégataire, service gardien, tiers digne de confiance ; motif de 3 à 500 caractères **scellé** (lu avec F4 seulement). `correction: true` pour une saisie erronée (nouvelle ligne, jamais d'effacement).
* **Aperçu** (`apercu: true`) : calcule les effets sans rien écrire : `autorite_retiree`, `autorite_accordee`, `sorties_retirees`, `aucun_titulaire_restant`, `autre_titulaire_a_examiner`.
* **Projection** : `autorite_parentale` est mise à jour dans la même transaction (les contrôles famille ne changent pas) ; retirer l'autorité retire le droit d'autoriser les sorties.
* **Fin de lien** `POST /dossier/liens/{id}/clore` (`personnes.gerer`) : dernier jour du lien, décision de nature `fin` dans l'historique.
* **Historique** `GET /dossier/liens/{id}/decisions` (`responsables.juridique.lire`) : motifs fermés sans F4 (`motifs_masques`).
* Agent en conflit d'intérêts sur l'élève : refusé (R-A18). Journal et événements (`lien.qualite_changee`, `lien.clos`) sans motif ni pièce.

## Hors lot (suites)
Procuration (ADM-83), correspondant, relais, bascule à la majorité (A4b) ; écrans web (A12c) ; mobile (A13) ; traitement des décisions lors d'une fusion de personnes.

## Vérifications
`cargo test -p ent-db --features labo --test administratif_a4a` ; clippy `-D warnings` ; matrice `separation.rs` (3 routes) ; compteurs règle 28 (+1 table RLS), registre des données +1, `TABLES_ELEVE` +1, `champs_chiffres` +1.

## Suites connues (contre-revue)
* `modifier_lien` refuse de changer l'autorité d'un lien déjà qualifié (passer par une décision) ; la clôture d'un lien porteur d'autorité exige `liens.juridique.gerer`.
* Lien de l'élève majeur : aucune autorité possible, pas de clôture.
* Fusion de personnes : refusée proprement tant qu'un lien en doublon porte des décisions (re-pointage des décisions à faire).
* Lecture : un agent en conflit d'intérêts ne voit jamais les motifs.
* À faire : rattacher une correction à la décision corrigée, verrou d'élève pour l'aperçu des titulaires restants, horloge de la vue `ent_eleve_lien_actif` (UTC) alignée sur le jour de l'établissement, tests de conflit d'intérêts en lecture et écriture.
