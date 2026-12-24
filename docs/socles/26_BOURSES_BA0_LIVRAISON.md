# Socle 26 — lot BA0 (correctifs urgents bourses) : livraison

Statut : **implémenté, testé localement** (non validé métier). Aucune migration.

| Réf. | Correctif | Où |
|---|---|---|
| BD-01 | La section « bourses » du dossier élève exige `bourses.gerer` (plus de lecture par le secrétariat `eleves.gerer` ni l'admin technique) ; parent : jamais. | `ent-db/src/service.rs` (`dossier_sections_for_actor`) |
| BD-02 | Le payload d'événement de décision ne porte que `{status}`. | `service.rs` (`decider_bourse`) |
| BD-03 | `decider_bourse` n'envoie plus de mail/push à la famille (donnée sensible, confirmation humaine requise). **Écart** : la tâche « informer le bénéficiaire » n'est pas créée (aucune migration dans ce lot) ; reportée au lot BA3. | `service.rs` |
| BD-04 | Plus d'un foyer payeur (restauration/internat) : aucune bourse répartie ; tâche `part_non_couverte` (catégorie `bourse`) « bénéficiaire à désigner ». Nature existante réutilisée. | `ent-db/src/finances.rs` |

Tests : `ba0_bd01_role_bourses_discret`, `ba0_bd04_bourse_deux_foyers_payeurs` (`tests_finances.rs`) ; suites finances/dossier existantes vertes (167).
