# Socle 51, lot PBA3-b : BTS, crédits, attestation, stages, pondération, « Mon BTS » (2026-12-19)

Conception : `LOTS_POSTBAC_PBA3_CONCEPTION.md` §5.4 à 5.6, §6, §7. **Aucune migration nouvelle** : les tables `ent_bts_credit`, `ent_bts_attestation` et `ent_bts_attestation_ligne` sont dans la 3023 (lot PBA3-a, PR 631).

## Implémenté
- **Serveur** (`ent-db/src/postbac_bts_credits.rs`, routes dans `ent-api/src/postbac_bts.rs`) :
  - `GET/POST /postbac/bts/eleves/{id}/credits` (droit `postbac.credits`) : état par épreuve avec proposition fondée sur un **bénéfice valide** ; décision humaine ; crédits **copiés du référentiel** ; unité validée avec pièce obligatoire ; retrait avec motif ; idempotent ; épreuve facultative refusée.
  - `POST .../credits/diplome` : 120 crédits d'un coup, pièce obligatoire, fondement `diplome`.
  - `GET/POST .../attestations`, `GET /postbac/bts/attestations/{id}/pdf` : date de consultation du conseil obligatoire (jamais future), lignes figées, PDF (`ent-pdf`) avec empreinte relue à la lecture, remplacement sans perte de l'ancienne. Lecture : `postbac.credits`, l'étudiant lui-même, ou les responsables légaux **d'un mineur** (R-PBA4) ; sinon « introuvable ».
  - `GET /postbac/bts/stages/controle` : jours ouvrés planifiés (dispositif `stage_sts`) face à l'exigence du référentiel, alertes minimum, gratification (> 44 jours), plafond (> 132 jours), apprenti « sans objet ».
  - `GET /postbac/bts/ponderation` : heures hebdomadaires en dixièmes, coefficient 1,25, **lecture seule, aucun lien avec la paie** ; un service compté une fois par agent.
  - `GET /postbac/bts/tableau` (cinq tuiles) et `GET /postbac/bts/moi` (page de l'étudiant : modes, **dates** de CCF à venir, jamais de note, bénéfices, crédits décidés, attestations, stages).
- **Web** (`ent-web-app/src/modules/postbac/bts_credits.rs`) : sections « À suivre », « Crédits et attestations », « Stages », « Pondération » dans l'onglet BTS de `/web/postbac` ; page `/web/postbac/mon-bts`.
- `postbac_ref` : les détenteurs de `postbac.bts` ou `postbac.credits` lisent aussi les listes de choix.

## Limites connues (à traiter, rien n'est caché)
- **Mobile « Mon BTS » non fait** (Android et iOS, lecture seule, D-003) : la route `/postbac/bts/moi` est prête ; il reste les fichiers `Bts.kt`/`Bts.swift`, le contrat `contrat/mobile` et le registre des modules.
- **Pas d'entrée de menu pour l'étudiant** vers `/web/postbac/mon-bts` : les tests de navigation figent la liste du profil élève ; à ajouter avec l'écran mobile.
- **Pas de téléversement de pièce dans l'écran** : une unité validée et le diplôme passent par l'API avec l'identifiant de l'objet. L'écran attribue un crédit proposé par un bénéfice, le retire avec motif, délivre l'attestation.
- **Durée chez un même organisme** : approchée par la plus longue période (les conventions arrivent avec le lot ST1 b du socle 39). Les périodes visant un groupe ne sont pas comptées (classe ou étudiant seulement).
- **Événements** (`postbac.credits_attribues`, `documents.genere`) et notifications : non émis, comme dans PBA3-a ; à ajouter avec le registre d'événements.
- Seuil d'alerte d'échéance d'habilitation : 180 jours en dur (réglage S-5119 non créé).
- **Tests** : 2 scénarios PostgreSQL (`tests_postbac_pba3b.rs`, feature `labo`) et 2 tests purs ; la compilation des tests d'`ent-db` dépasse la mémoire du poste, ils sont à voir en CI. Web : 6 tests de modèle, clippy `-D warnings` et fmt verts.
- Aucun scénario de base pour les stages et la pondération (ils exigent services et périodes du socle 39) : seules les règles pures sont testées.
