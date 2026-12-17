# Socle 23, lot B4 — procès-verbal et synthèse des délégués (livraison, première tranche)

**Fait (2026-12-07)** — migration `2464_conseils_b4_pv`, types `ent-types::conseils` (suite), service `ent-db::conseils_b4`, 2 événements (`conseils.pv_produit`, `conseils.synthese_validee` : identifiant du conseil seulement). Aucun nouveau droit : `conseils.tenir` (B3) et les rôles de la séance (président effectif, secrétaire).

| Spec | Réalisation | Test |
|---|---|---|
| BUL-148 notes du PV (synthèse de la classe, interventions des délégués), en brouillon, pendant ou après la séance ; président effectif ou secrétaire de séance | `noter_pv_a` (4000 caractères, au moins un texte, version à chaque remplacement) | `pv_du_brouillon_a_la_validation` |
| BUL-150 aperçu à relire : date, présidence effective, présents / excusés / absents, **liste des décisions** (mentions, proposition, avis) **sans** l'appréciation ni les échanges individuels (§7.6) | `apercu_pv_a` (calculé, déterministe ; pas de génération par l'IA) | idem |
| BUL-151 validation par le président seul, conseil `tenu`, synthèse présente ; PV figé ensuite (service et déclencheur), jamais supprimé | `valider_pv_a`, `cns_pv_garde` | idem |
| BUL-152 synthèse pour les délégués : 2000 caractères, **aucune donnée individuelle** (nom ou prénom d'un élève de la classe, mot entier, casse ignorée : refus), validée par le président puis figée | `noter_synthese_delegues_a`, `valider_synthese_delegues_a`, `lire_synthese_delegues_a`, `cite_un_eleve` | `synthese_anonyme_des_delegues`, test unitaire |

**Contre-revue (review-sonnet, 2026-12-07)** : corrigés : le président valide **ce qu'il a relu** (`valider_pv_a` prend la version vue, `valider_synthese_delegues_a` la date de modification vue ; une version plus récente est un conflit), ligne verrouillée à la validation, un procès-verbal validé a toujours sa synthèse (CHECK), noter les seules interventions ne efface plus la synthèse, la synthèse des délégués se valide une fois le conseil `tenu` comme le PV, refus du déclencheur (figé) rendu en conflit et non en panne, contrôle des noms insensible aux accents, refus des caractères invisibles et des espaces exotiques, élèves de la classe pris à la date d'arrêt **et** à la date du conseil. Tests : accents, caractère invisible, UPSERT direct sur ligne validée, version périmée.

**Résiduels assumés** : le procès-verbal validé ne fige que ses deux textes (pas de capture des présences et des décisions : l'aperçu les recalcule ; une réouverture motivée devra invalider ou régénérer le PV) ; pas d'historique des brouillons ; `clos` n'existe pas encore comme geste : il devra exiger un PV et une synthèse validés ; `DecisionPvDto` (élève, proposition, avis) est réservé au président et au secrétaire : la diffusion aux délégués sera la synthèse anonyme, jamais cet aperçu ; la détection de noms reste un filet (surnoms, fautes, noms de moins de trois lettres).

**Hors tranche** : versement du PV au socle 7 (document émis immuable : `document_id` reste vide) et consultation par la direction, le PP et les présents ; génération par l'IA (N2) ; avis sur les vœux et les spécialités (D. 331-38, socle de l'orientation) et décision d'orientation ; réouverture motivée ; notification `conseils.pv_disponible` (socle 8) ; durée de conservation (Q-BU12 : purge dédiée, la suppression est interdite en base en attendant) ; routes HTTP et écrans.

**Limites connues** : le contrôle « aucun élève cité » ne voit que les noms et prénoms de la classe (pas les surnoms, ni les élèves d'autres classes, ni les accents différents) : c'est un filet, la relecture du président reste la règle ; le procès-verbal s'écrit pendant ou après la séance, pas avant ; la clôture définitive du conseil (`clos`) n'est pas encore un geste.

**Dépendances** : B3 (PR empilée), donc B2 (PR 379).
