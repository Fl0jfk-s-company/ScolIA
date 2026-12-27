# Socle 27 — Écrans de conformité (registre, durées, analyse d'impact) — livraison

**État (2026-12-26)** : implémenté et testé en local. Non validé pilote. Conception : `27_RGPD.md`, lots G1, G2 et G9.

## Ce qui est livré

| Page | Adresse web | Contenu |
|---|---|---|
| Protection des données | `/web/rgpd` | ce qui est à jour, ce qui reste à relire, accès aux pages du domaine, sous-traitants, mentions d'information à télécharger |
| Registre des traitements | `/web/rgpd/registre` | fiches préremplies depuis le catalogue ; accepter les propositions en une fois, corriger, ajouter ou retirer une fiche locale ; destinataires et transferts ; export PDF |
| Durées de conservation | `/web/rgpd/durees` | durée proposée, bornes, raison ; ajuster une durée, valider les règles |
| Analyse d'impact | `/web/rgpd/analyse-impact` | questionnaire et mesures préremplis, corrections, validation, révision |

Serveur : `ent-api/src/rgpd_conformite.rs` (26 routes), formes JSON dans `ent-types/src/rgpd_conformite.rs`. Aucune migration : les tables des lots G1, G2 et G9 suffisent.

## Règles tenues

- Le catalogue est une **proposition**. Rien n'est marqué validé sans geste d'une personne autorisée, et aucun écran n'écrit « conforme » (R-RG9).
- Le délégué à la protection des données est facultatif. La direction propose les durées ; seule la personne qui porte le droit `conservation.regles.valider` les valide.
- Une durée ne sort pas des bornes du catalogue. Aucun écran ne lance d'élimination.
- Une base légale qui demande un arbitrage reste signalée, elle n'est pas choisie en silence.
- Autorisation côté serveur sur chaque route, cloisonnement par établissement (`TenantTx`, RLS).

## Menu

« Protection des données » pour les profils autorisés, « Signaler un incident de données » pour les personnels, « Mes données » pour tous, dans le menu du compte.

## Correction jointe

Déclaration d'absence : l'aide de la pièce jointe annonçait à tort un traitement de santé. Elle dit maintenant ce qui se passe réellement, et une case « Cette pièce contient une information de santé » permet de le signaler.

## Tests

- `ent-db` : `tests_rgpd_ecrans` et la suite RGPD, conservation et violations (118 essais).
- `ent-api` : `tests_rgpd_conformite_http` (session, droits, cloisonnement).
- Web : `modules/rgpd_conformite/modele.rs`, menu, rendu serveur des pages (`tests/rgpd_violations.rs`).

## Limites

- Les libellés juridiques du catalogue restent à relire par un juriste ou un délégué.
- Pas d'écran mobile : tâche de direction, laissée au web (D-003).
- L'export des données des parents n'inclut pas encore les fiches de dialogue d'orientation (en attente de l'entrée du module dans `ENT`).
