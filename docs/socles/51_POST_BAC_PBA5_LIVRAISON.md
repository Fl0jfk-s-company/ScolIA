# Socle 51, lot PBA5 : bourses et assiduité étudiante, liste CROUS (livraison)

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k-pba5` (sur ENT, indépendante de PBA1). **Statut :** serveur implémenté et testé en local (labo PostgreSQL 16) ; pas de route ni d'écran ; **pas prêt pilote**.
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §11, §20.4, §25 ; R-PBA19, R-PBA20, R-PBA21. **Migration :** **3026**, en fin de `MIGRATIONS` (règle 38).

## Livré

| Action | Livré |
|---|---|
| PBA-151 | `postbac_boursier_declarer` / `_retirer` : déclaration par année et par source (étudiant, CROUS, secrétariat), **sans échelon**. |
| PBA-153 | `postbac_justificatif_demander` : boursier déclaré seulement, une demande ouverte à la fois, délai 1 à 60 jours (8 par défaut). |
| PBA-154 (gestionnaire) | `postbac_justificatif_reponse` (pièce facultative) puis `postbac_justificatif_conclure` : `justifie`, `non_justifie` (réponse reçue ou échéance passée), `sans_reponse` (échéance passée, aucune réponse). Conclusion non modifiable (base). |
| PBA-155 | `postbac_dispense_enregistrer` (direction, `postbac.crous.signer`) : exclut le signalement sur sa période (R-PBA21). |
| PBA-156 | `postbac_liste_preparer` (une liste non signée par année), `_ajouter` (contrôles : boursier, dispense, **un mois** R-PBA19, procédure contradictoire conclue en défaveur, même étudiant), `_retirer`. |
| PBA-157 | `postbac_liste_signer` (direction, R-PBA20) : revérifie chaque ligne, refuse une liste vide ; la liste est ensuite **figée** par la base (lignes, signature). |
| PBA-158 | `postbac_liste_transmettre` : après signature, une fois, pièce facultative. |
| Lecture | `postbac_liste_lire` : consultation journalisée. |

Droits : `postbac.crous` (vie scolaire, secrétariat) et `postbac.crous.signer` (direction), établissement seulement, **aucun rôle par défaut**.

## Hors du lot

Seuil d'assiduité S-5100 et liste des boursiers sous le seuil (PBA-152), alerte « boursier passé en apprentissage » (PBA-159, après PBA1 et PBA6), réponse de l'étudiant en libre-service (PBA-154), désignation de destinataires (PBA-160), attestations (PBA-161), IA (PBA-156), événements, routes et écrans, conservation 3 ans des listes (§22.3).

## Tests

`tests_postbac_pba5.rs` : parcours complet (droits, boursier requis, procédure, échéance, un mois, dispense accordée avant signature, liste figée, transmission, liste vide). Compte RLS : +5 ; catalogue d'actions : 370.

## Suite du lot (2026-12-26) : codée, ni compilée ni testée à l'écriture

Migration **7745** (`7745_postbac_pba5_suite.sql`), service `ent-db/src/postbac_pba5_suite.rs`.

| Action | Livré |
|---|---|
| PBA-152 | Réglage par établissement (direction) : présence minimale 80 %, période 30 jours, justificatif 8 jours, délai après information 8 jours. Suivi des boursiers : présence sur la période (jours dispensés écartés), sous le seuil, absences de moins d'un mois signalées à part. Web. |
| PBA-154 | Réponse écrite de l'étudiant (une fois), sans pièce (dépôt au secrétariat). Web et mobile. |
| PBA-159 | Alerte dans le suivi : boursier en apprentissage (période de statut en cours ou à venir) ou parti, tant qu'il n'est pas sur une liste de l'année pour ce motif. Pas de notification. |
| PBA-160 | L'étudiant majeur désigne ou retire un responsable rattaché, destinataire des avis de ce lot seulement (aucun accès au dossier). Web et mobile. |
| PBA-266 | Information de chaque étudiant porté sur la liste (ENT, courrier, main propre), observations de l'étudiant ; **la signature est refusée** sans information et avant la fin du délai (R-PBA42). |
| Réouverture | Listes de l'année affichées et rouvrables, signées comprises. |

Restent : pièce jointe déposée par l'étudiant, attestations (PBA-161), événements `postbac.*`, conservation 3 ans des listes, écran web de l'élève dans le menu (lien sur l'accueil seulement).
