# Socle 40, lot R1 : le droit au repas (livraison, première tranche)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-afurbg`. **Conception :** `docs/socles/40_RESTAURATION.md` §8, §20.1–20.2, §26.2 (branche `ent-mc0hoe`). **Migrations :** 2803, 2804 (plage 2800–2819 du socle 40). `MIGRATION_TAG` inchangé. Dépend de R0 (versé, #278).

Ce lot pose le cœur du droit au repas : **une seule fonction** décide si un repas est dû (R-RS5), les non-repas ont une cause codée et viennent d'un port idempotent (R-RS6, R-RS7). Il ne crée aucun écran.

## Ce qui change

| Élément | Livré |
|---|---|
| Fonction de droit (`domain-eleve::repas_droit`) | `calculer_droit` : service ouvert ? repas dû (forfait : jour inscrit ; réservation : confirmée ; ticket : jamais, payé au passage) ? cause de non-repas (la plus forte l'emporte, toutes gardées pour l'explication) ? Résultats `du`, `non_du` (+ cause), `hors_droit` (passage sans droit), `rien`. `expliquer_droit` : phrases fixes, jamais un motif saisi. DC-07 impossible : voyage, stage, sortie, exclusion retirent le repas **pour tous les usages**. |
| Services (2803) | horaires (`heure_debut`, `heure_fin`) et jours d'ouverture sur `ent_repas_activite` (R-RS4 : réglages, plus de constantes) ; `ent_repas_point_service` ; `ent_repas_formule` (un code par service, ouverte aux DP, internes, externes, commensaux, heures limites). |
| Non-repas (2804) | `ent_repas_non_repas` : causes codées (13), source (calendrier, absence, discipline, santé, stage, internat, sortie, famille, établissement), unicité du fait source (idempotent), **jamais supprimé ni réécrit** (déclencheur), annulation avec auteur. Vue `ent_repas_non_repas_v` : un seul flux avec les dispenses de R0 (`panier_fourni` lu comme `panier_famille`). |
| Port des socles sources | `retirer_repas(eleve, du, au, cause, source, source_id)` et `rendre_repas(source, source_id)` : idempotents, annulation à la source sans suppression, services de repas actifs (midi, soir). Les saisies `famille` et `etablissement` n'entrent pas par ce port. |
| Secrétariat | `non_repas_poser_for_actor` (droit `repas.gerer`, cause codée, délai de 7 jours, la fermeture ne se pose pas à la main) ; `non_repas_annuler_for_actor` (un non-repas venu d'un autre module s'annule à la source). |
| Calendrier des droits | `droits_eleve(eleve, du, au)` et `droit_repas(eleve, service, jour)` : grille datée → forfait, non-repas, passages, fermetures lues au calendrier du socle 5 (vacances, fériés, ponts, fermetures, sans cours ou sans élèves, tout l'établissement ou ciblant la restauration) et à l'ancienne table des vacances. |
| API | `GET /eleves/{id}/repas/droits?du&au` (mêmes accès que la section « repas » du dossier), `GET/POST /repas/points-service`, `POST /repas/services/{id}/horaires`, `GET/POST /repas/formules`, `POST /repas/non-repas`, `POST /repas/non-repas/{id}/annuler`. |

## Choix par défaut, à relire

1. **Formule d'un élève** : `forfait` quand une grille datée le couvre, sinon aucune. Réservations et tickets arrivent avec R4 ; la fonction de droit les connaît déjà.
2. **Demi-journées de fermeture** : un événement qui ne couvre que l'après-midi du premier jour ou le matin du dernier ne ferme pas le service (le repas reste dû). À affiner avec les horaires du service.
3. **Port** : appelé par les services du cœur, sans droit de rôle (comme les autres ports système) ; il refuse les sources `famille` et `etablissement`.

## Reste du lot R1 (non fait ici)

- Branchement effectif des socles sources sur le port (sorties 42, stages 39, discipline 13, internat 41, absences 12) : chaque socle appelle `retirer_repas` / `rendre_repas` à son fait ; les causes et sources sont prêtes.
- Inscriptions datées créées à la validation de l'inscription (socle 3), inscription en lot et reconduction (RES-120, 125, 133, 134), vue des incohérences (RES-124), réaction à `eleve.regime_changed`.
- Branchement de la facture et de la prévision sur `calculer_droit` (le lot R6 pour l'argent, R3 pour la prévision).

## Tests

- `domain-eleve` `repas_droit` (10) : forfait, DC-07, cause la plus forte, service fermé, réservation, ticket, hors droit, cause sans repas dû, jours d'ouverture, codes stables.
- `ent-db` `tests_restauration_r1` (5, base locale) : droit unique et DC-07, idempotence et annulation à la source, déclencheurs (suppression, réécriture), cause la plus forte avec dispense de R0, fermeture du calendrier, passage hors droit, non-repas du personnel (droits, délai, cause codée en base, clé composite), horaires, formules, points de service.

## Compteurs (règle 28)

Tables avec RLS **+ 3** (`ent_repas_point_service`, `ent_repas_formule`, `ent_repas_non_repas`), registre des données **+ 3**, registre de fusion **+ 1**, liste de `migrate.rs` **+ 2** (2803, 2804, en fin de tableau), `Action::TOUTES` inchangé (droit `repas.gerer` existant).
