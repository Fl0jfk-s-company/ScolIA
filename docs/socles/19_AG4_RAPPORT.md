# Socle 19 — rapport du lot AG4 (rendez-vous individuels, serveur)

**Date :** 2026-12-10 — **Branche :** `claude/project-thread-c4cpzn` (partie d'`origin/ENT`). **Niveau :** implémenté et testé en local ; non validé par Florian, pas prêt pilote. Migration **2384**.

## 1. Livré
| Élément | Où |
|---|---|
| Tables `ent_agenda_rdv` (nature, `restreint` généré, contrainte d'exclusion par hôte), `_participant`, `_proposition`, `_fait` (ajout seul), `_suite` (chiffrée, ajout seul) ; RLS posée ; registre des données et des champs chiffrés à jour | `migrations/2384_agenda_rdv.sql`, `registre_donnees.rs`, `champs_chiffres.rs` |
| Service : proposer (AGD-150, 159, 176), demander (151), répondre par des créneaux et reporter (153, 161, 171), refuser (154), choisir (156), annuler (162, 163), empêchement (164), honoré / non venu (169), suite (170), ajouter un participant (165), mes rendez-vous (173), fiche de l'hôte (172, 175), revue des liens rompus (R-AG13) | `ent-db/src/agenda_rdv.rs` |
| Actions `agenda.rdv.proposer` (professeur : ses classes), `agenda.rdv.convoquer`, `agenda.rdv.gerer_service` | `ent-auth` |
| Routes `/agenda/rdv`, `/agenda/rdv/demandes`, `/agenda/rdv/{id}[/fiche|creneaux|refuser|choisir|annuler|empechement|marquer|suite|participants]` ; revue R-AG13 dans la boucle des rappels | `ent-api` |

## 2. Règles et pièges couverts (un test chacun, `tests_agenda_ag4.rs`)
R-AG3 et piège 5 (fil en ajout seul, annulation sans suppression) ; R-AG4 (deux confirmations simultanées : une seule, conflit lisible) ; R-AG7 (nature restreinte : aucun motif, invisible du gestionnaire de service, aucun nom d'élève dans l'avis) ; R-AG9 (périmètre de l'élève exigé, 404 sinon) ; R-AG12 et piège 1 (même foyer participant, autre foyer informé sans heure ni lieu, interdiction : un seul responsable invité, aucun avis ni lecture pour les autres) ; R-AG13 (lien suspendu : « à revoir », une seule fois) ; R-AG14 (élève majeur : lui seul invité) ; R-AG24 (plafonds de demandes) ; délais (S19-01, S19-02) ; motif et suite chiffrés.

## 3. Choix par défaut, à relire
1. L'hôte n'est pas un participant : il est porté par `hote_user_id` (une seule exclusion par hôte).
2. Famille : annulation libre jusqu'à 2 h avant, choix jusqu'à 1 h avant, proposition au moins 1 h à l'avance, horizon 180 jours (réglages futurs par offre).
3. Gestionnaire de service : même groupe de rôles que l'hôte (direction, administratif et admin ensemble ; CPE seul) ; jamais sur un rendez-vous restreint.
4. Sous interdiction, un seul responsable est invité ; l'avertissement de l'hôte et de l'accueil « sans motif » (R-AG12) reste à brancher avec le socle 14.
5. Élève mineur qui demande : ses responsables sont seulement informés de l'existence ; nature restreinte : jamais.

## 4. Reste du lot AG4
Disponibilités ouvertes (AGD-158, migration 2383), liens externes (AGD-178), plusieurs hôtes (AGD-177), reprogrammation en lot d'un hôte absent (AGD-180, R-AG17), carte d'action de la messagerie (AGD-152), écrans web et mobile.
