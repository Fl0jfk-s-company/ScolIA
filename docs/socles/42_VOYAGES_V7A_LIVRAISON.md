# Socle 42 « Sorties et voyages » — lot V7a « répercussions du cœur » : livraison

Branche `claude/project-thread-rwojxz` (partie de `ENT`, tête a0efc022). Conception : `docs/socles/42_SORTIES_VOYAGES.md` §6.4, R-SV3, R-SV35, VOY-240 à VOY-243.

**Statut : implémenté ; compilation vérifiée en local (lib, tests, ent-api), tests de base exécutés par la CI uniquement** (la crate `ent-db` en mode test dépasse la mémoire de la machine de développement) ; non validé par Florian, non prêt pilote.

## 1. Livré

Consommateur `d42.voyages_repercussions` (rejouable) sur trois événements du cœur :

| Événement | Effet | Mode |
|---|---|---|
| `eleve.sortie` avec `status = sorti` | participant des sorties **à venir** (ni `en_cours`, `rentree`, `close`, `refusee`, `annulee`) → `retire` (motif « autre », texte fixe) ; avoir **proposé** par la règle de désistement de V2a (`avant_depart_participant`) ; attendu de l'internat recalculé ; liste confirmée rouverte (à reconfirmer) | auto |
| `eleve.decede` (ou `eleve.sortie` d'un élève qui a un décès) | idem, motif « famille » (avoir à titre de motif légitime), quel que soit l'ordre de distribution des deux événements ; aucun mot du décès dans la trace ni l'avis | auto |
| `scolarite.classe_changed` | si la sortie visait l'ancienne classe (code, année de la sortie) et ne vise plus la nouvelle : tâche « garder ou retirer » pour l'organisateur | tâche |

- **Journal R-SV35** : table `ent_sortie_repercussion` (migration 730) : source (type et identifiant de l'événement), effet, mode, état, décision ; unique (événement, participant, effet) = idempotence ; ajout seul sauf la décision d'une tâche (une fois) ; RLS posée. Journal de la sortie : `repercussion_participant_retire`, `repercussion_decidee`.
- **R-SV3** : rien n'est envoyé aux familles ni aux prestataires. Seul le **porteur** reçoit un avis interne au texte fixe, **sans nom d'élève** ni motif.
- **API** : `GET /voyages/{id}/repercussions` (porteur et `voyages.participants`) ; `POST /voyages/{id}/repercussions/{rid}/decision` (`garder`, `retirer` = retrait motivé « décision de l'établissement » comme VOY-146, `ecarter`). Réponses sans nom : `participant_id` et `eleve_id` se résolvent dans la liste des participants (protections de la fiche déjà appliquées).
- **Fusion de fiches** : déjà portée par le registre de fusion (`ent_sortie_participant` suit l'élève conservé) ; la nouvelle table reste sur la fiche d'origine (historique).

## 2. Compteurs

`Action::TOUTES` inchangé (droits `voyages.participants` réutilisés). Tables avec RLS : base ENT **+ 1** (`ent_sortie_repercussion`, `tests_rls.rs`). `MIGRATION_TAG` inchangé (730 < 6429). Migration 730 en fin de tableau (règle 38), additive.

## 3. Tests

`tests_voyages_v7.rs` : départ (retrait, avoir proposé après versement, trace avec source, avis sans nom, rejeu sans doublon), décès (motif famille, ordre des événements), départ futur et sortie déjà partie (rien), changement de classe (tâche, décision garder/retirer, conflit, refus d'un parent, valeur invalide), journal en ajout seul.

## 4. Reste à faire (V7b et suivants)

Lignes du §6.4 non couvertes : `eleve.majeur`, `lien.autorite_modifiee` et `desaccord_declare`, `interdiction.creee`, `ost.connue`, `payeurs.modifies`, `aide.accordee`, `sante.pai_*`, `restauration.regime_modifie`, `edt.version_publiee`, `agent.engagement_clos`, `assurance.attestation_deposee`, `facturation.payee`, `annee.cloturee`, ainsi que « proposition d'ajout » quand l'élève rejoint la classe visée et l'avenant proposé de la cuisine et du car. Un départ **daté du futur** (`status = actif`) n'est traité qu'à l'émission d'un événement ultérieur : à brancher sur la tâche nocturne de clôture. Écran Leptos des tâches : à faire.

## 5. Lot V7b (sans migration, même consommateur)

| Événement | Effet | Mode |
|---|---|---|
| `personnel.engagement_suspendu` | si l'agent encadre une sortie à venir qui chevauche la suspension : avis interne au porteur (« encadrant indisponible »), journal de la sortie `repercussion_encadrant_indisponible` avec la source ; le motif de la suspension n'est jamais lu | tâche |
| `referentiel.annee_cloturee` | sorties de l'année ni closes, ni refusées, ni annulées, ni en brouillon : avis à la direction (`voyages.valider`), journal `repercussion_annee_cloturee` par sortie | tâche |

Idempotence : le journal de la sortie porte `type:identifiant` de l'événement ; un rejeu n'ajoute rien. Reste du §6.4 : voir §4.
