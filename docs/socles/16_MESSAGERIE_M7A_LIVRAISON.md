# Socle 16 — lot M7a (mots du carnet et prise de connaissance signée) : livraison

Conception suivie : `docs/socles/16_MESSAGERIE.md` §18, §19.6 (MSG-117, 120, 143, 144, 240, 241, 243), R-M35, R-M36, Q-M16, CM-63.
Branche : `claude/project-thread-whio6w`, issue de `ENT` (be96dc230). Migration **496**. Niveau : **implémenté et testé en local, non validé par Florian, non prêt pilote.**

## Fait
| Sujet | Où | Test |
|---|---|---|
| Un mot est un message `mot` d'un fil `carnet`, un par élève et par foyer (élève majeur : son fil, jamais lu des parents) ; fil ouvert réutilisé, nouveau fil si l'ancien est clos, refus (409, aucun foyer servi) si le fil est gelé | `msg_m7.rs` (`ecrire_mot_for_actor`), migration 496 | `m7_mot_ecrit_lu_et_signe`, `m7_ecriture_droits_et_validation`, `m7_mot_refuse_si_carnet_gele_et_nouveau_fil_si_clos` |
| Écriture : droit `suivi.eleve` sur l'élève (D7) et élève non caché ; remise suivant la plage calme ; avis neutre ; événement sans texte | idem | `m7_ecriture_droits_et_validation` |
| Types du §18 ; observation = catégorie comportement ou travail ; « les deux » seulement avec signature | `valider_mot`, CHECK | `m7_validation_pure` |
| Signature : titulaire avec autorité parentale, lien communicant (interdiction relue) ; élève majeur ; jamais un mineur ; une fois ; preuve (version, empreinte SHA-256) en ajout seul | `signer_mot_for_actor` | `m7_signature_refusee_mineur_tiers_interdit`, `m7_mot_ecrit_lu_et_signe` |
| Un mot signé ne se corrige plus (déclencheur) | migration 496 | `m7_mot_signe_fige_et_signature_ajout_seul` |
| Carnet d'un élève tel que vu : famille (son foyer, sans liste de signataires), personnel (signataires), élève (sans « responsables seulement ») | `carnet_de_l_eleve_for_actor` | `m7_mot_ecrit_lu_et_signe` |
| MSG-243 signatures manquantes (auteur, ou élève suivi) | `mots_a_signer_for_actor` | `m7_signatures_manquantes` |
| Isolation entre établissements | RLS 496 | `m7_isolation_entre_etablissements` |

Routes (4) : `POST /messages/mots`, `GET /messages/mots/a-signer`, `POST /messages/mots/{id}/signer`, `GET /eleves/{id}/carnet-messagerie`.

## Vérifications exécutées
- ent-db (labo, base PostgreSQL 16 locale) : 7 tests M7a verts ; gardes `garde_messagerie_lecture` (3), `registre_donnees` (toutes), `tests_rls` (comptes) verts.
- `cargo check -p ent-api --features labo --locked` vert. rustfmt appliqué aux deux fichiers neufs seulement.
- **Non exécutés ici** (mémoire de la machine, build complet des tests d'ent-db tué par le noyau) : suite complète d'ent-db, clippy, tests de séparation d'ent-api, inventaire des routes. À faire par la CI.

## Écarts et choses à ne pas présenter comme faites
1. Reprise de l'ancien carnet (MIG-5), mot écrit par la famille (`mot_famille`), mot en lot (MSG-242), citation dans la discipline (MSG-244) : **M7b**.
2. Relance de signature par le socle 8 et nature `mot_a_signer` : non déclarées ; l'avis d'arrivée du mot est celui du gabarit neutre de la messagerie.
3. Un mot « aux responsables seulement » n'a d'effet que pour l'élève majeur et pour les familles à venir : l'élève mineur ne lit déjà pas le fil carnet.
4. Export RGPD et purge des mots : avec M11 (tables classées `perso`, sans `export`).
5. Durée de conservation des observations (fin de l'année suivante, §15) non appliquée : M11.
6. Les compteurs partagés (`tests_rls.rs`) sont un point de conflit avec les autres fils : à recalculer à la fusion.

## M7b (suite, migration 497) : mot écrit par la famille
`ecrire_mot_famille_for_actor` (MSG-121, route `POST /messages/mots/famille`) : titulaire avec autorité parentale, droit « vie scolaire », lien communicant (interdiction relue) ; objet retard, absence, demande ou information ; le mot va dans le fil carnet de son foyer ; les personnels sont prévenus par l'avis neutre. Colonne `ent_msg_mot.objet` ; un mot de famille ne demande jamais de signature. Test `m7b_mot_famille_ecrit_lu_du_personnel_et_refus`. Toujours hors lot : reprise MIG-5, mot en lot (aperçu), citation disciplinaire, relance de signature.
