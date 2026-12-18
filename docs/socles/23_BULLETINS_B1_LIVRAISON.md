# Socle 23, lot B1 — conseils de classe : modèle et planification (livraison)

**Fait (2026-12-06)** — migration `2461_conseils_b1_modele`, règles pures `domain-eleve::conseil_planif`, types `ent-types::conseils`, service `ent-db::conseils_b1`, 3 droits (`conseils.planifier`, `conseils.deleguer`, `conseils.parametrer`), 6 événements `conseils.*` (identifiants, codes et dates seulement).

| Spec | Réalisation | Test |
|---|---|---|
| R-B4 mentions : jamais « avertissement » ni « blâme » | service **et** CHECK SQL | `mentions_sans_sanction` |
| R-B2 machine d'états et verrou en base ; journal d'ajout seul écrit par déclencheur | `cns_conseil_garde`, `cns_conseil_transition` | `machine_d_etats_et_verrou_en_base` |
| §7.2 un conseil vivant par (classe, période) ; refus avant l'arrêt de la classe ; avertissements d'horaire (avant 17 h) et de personne convoquée ailleurs ; salle prise refusée | `planifier_conseil_a` | `planification_refus_et_avertissements`, `report_annulation_et_salle` |
| CB-06 report motivé (un conseil préparé retombe à planifié), annulation motivée | `reporter_conseil_a`, `annuler_conseil_a` | `report_annulation_et_salle` |
| CB-01 présidence déléguée, même le jour du conseil ; la plus récente délégation en cours l'emporte | `deleguer_presidence_a`, `president_effectif_a` | `presidence_deleguee` |
| BUL-105 série (période, niveau) et conseils de ses classes, tout ou rien | `creer_serie_a` | `serie_tout_ou_rien` |
| BUL-109, R-B6 participants calculés (président, secrétaire, PP, professeurs de la classe) ; invité pour un cas lié à un élève | `calculer_participants_a`, `ajouter_participant_a` | `participants_et_invite_pour_un_cas` |
| D-017 droits | direction : tout ; secrétariat : planifier ; professeur et parent : rien | `droits_et_evenements` |

**Écarts assumés avec le §21** : pas de `delegation_id` sur le conseil (référence circulaire ; la présidence effective se lit dans `cns_delegation`) ; personnes = comptes `ent_user` (délégués sans compte : socle 46) ; `instantane_id` / `instantane_version` sans clé étrangère jusqu'à B2.

**Hors lot (suites)** : convocations par le socle 8 (BUL-110), calendrier famille (BUL-112/113), copie de la série de l'an passé (BUL-114), professeurs de groupes et CPE de référence dans les participants (B2, D-022), avertissement R-B04 « moins de 3 conseils » (fonction pure faite, branchement avec le rapport de B2), routes HTTP et écrans.

**Dépendances** : aucune sur B0 (PR 271) ; la migration 2460 de B0 reste libre dans la plage.
