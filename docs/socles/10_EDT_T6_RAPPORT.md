# Socle 10 — lot T6 (contraintes d'établissement et campagne de vœux) — rapport de code

Branche `claude/project-thread-75i3xb`, base `origin/ENT` (2026-12-05).
Conception : `docs/socles/10_EMPLOI_DU_TEMPS.md` §12 (sur `origin/ent-mc0hoe`), EDT-122 à 125, EDT-140 à 146, EDT-197.
**Niveau : implémenté + testé en local (PostgreSQL 16) ; CI GitHub non lancée ; non validé par Florian, pas prêt pilote.**

## Migrations
| N° | Fichier | Contenu |
|---|---|---|
| 450 | `450_edt_t6_contraintes_etab` | `ent_edt_contrainte_etab` : nature (plage interdite, pause minimale, amplitude maximale, plafond de trous, réunion régulière, déplacement entre sites, verrou de lieu, indisponibilité de lieu), cible typée (site, niveau, classe, groupe, lieu, couple de sites : clés étrangères, un seul choix), force dure ou souple + niveau faible/normal/fort (jamais de poids), retrait sans suppression |
| 451 | `451_edt_t6_voeux` | `ent_edt_voeu_campagne` (brouillon → ouverte → close, une seule non close par année), `ent_edt_voeu` (cinq motifs codés, commentaire ≤ 300, arbitrage, satisfaction et raison codée pour T8b), `ent_edt_voeu_journal` en ajout seul, déclencheur qui fige les vœux d'une campagne close |
| 456 | `456_edt_t6_rls_permissive` | RLS d'établissement des 4 tables (après 455, donc après 580) |

Aucune colonne JSON ni tableau (D-036). Aucune migration existante modifiée. `MIGRATION_TAG` inchangé. Registre des tables : +4 ; compte de `tests_rls.rs` : +4.

## Droits (fonction `socle_10_edt`)
`edt.contraintes_gerer` et `edt.voeux_gerer` (direction, secrétariat), `edt.voeux_arbitrer` (direction seule), `edt.voeux_saisir` (professeur). Vie scolaire, familles, élèves : aucun.

## Actions réalisées
| Action | Fonction (`ent-db`) | Route |
|---|---|---|
| 122, 123, 125 déclarer une contrainte | `edt_contrainte_etab_creer` | `POST /edt/annees/{id}/contraintes` |
| lister, retirer | `edt_contraintes_etab_lister`, `edt_contrainte_etab_retirer` | `GET …/contraintes`, `DELETE /edt/contraintes/{id}` |
| 197 reconduire N → N+1 (contraintes) | `edt_contraintes_etab_reconduire` | `POST /edt/annees/{cible}/contraintes/reconduire` |
| reprise de 083 | `edt_contraintes_etab_reprendre_083` | `POST …/contraintes/reprise-083` |
| 140 créer, ouvrir la campagne | `edt_voeu_campagne_creer`, `edt_voeu_campagne_ouvrir` | `POST /edt/voeux/campagnes`, `…/{id}/ouvrir` |
| 141 saisir, modifier, retirer, « rien à demander » | `edt_voeu_poser`, `edt_voeu_modifier`, `edt_voeu_retirer` | `POST …/{id}/voeux`, `PUT`/`DELETE /edt/voeux/{id}` |
| 141, 197 reprendre ses vœux de l'an passé | `edt_voeux_reconduction_propositions`, `edt_voeu_reconduire` | `GET …/{id}/reconduction`, `POST …/{id}/reconduire/{voeu}` |
| 142 relancer | `edt_voeu_campagne_relancer` | `POST …/{id}/relancer` |
| 143 synthèse | `edt_voeux_synthese`, `edt_voeux_lister_campagne` | `GET …/{id}/synthese`, `GET …/{id}/voeux` |
| 144 arbitrer | `edt_voeu_arbitrer` | `POST /edt/voeux/{id}/arbitrage` |
| 145 voir le retour | `edt_voeux_mes` | `GET …/{id}/mes-voeux` |
| 146 clore | `edt_voeu_campagne_clore` | `POST …/{id}/clore` |

## Règles réalisées
- **Un professeur ne lit jamais les vœux d'un collègue** : lectures filtrées sur son compte, modification et retrait d'un vœu d'autrui répondent 404, la liste et la synthèse sont réservées à `edt.voeux_gerer` (403).
- **Aucun motif de santé** (R-E29) : cinq motifs codés seulement, test de schéma sur les noms de colonnes ; commentaire de 300 caractères lu par son auteur et l'encadrement.
- **Budget** : plafond par campagne (défaut 5) ; les indisponibilités statutaires (motif ≠ autre), les créneaux RCD (R-05) et la réponse « aucun » ne le consomment pas (R-E28). Une indisponibilité « autre » est un vœu fort arbitré par la direction.
- **Statutaire = dur d'emblée**, mais reconduit **en attente** l'année suivante (une décision de temps partiel vaut pour une année).
- **Figé à la clôture** : refus côté service (409) et déclencheur côté base ; journal en ajout seul, sans texte de commentaire.
- **Reconduction** : rien n'est repris d'office ; le professeur voit ses propositions et reconduit une à une (une seule fois chacune). Contraintes : cibles classe et groupe non reconduites, dates décalées, rejouable sans doublon.
- **Contraintes** : déplacement entre sites, verrou et indisponibilité de lieu toujours durs ; doublon actif refusé (409) ; cible hors établissement refusée.
- **Événements** : ouverture (invités), relance (retardataires), clôture, arbitrage ; aucun nom ni commentaire dans les charges.

## Tests
- `tests_edt_t6.rs` : 5 scénarios Postgres (contraintes et droits, reconduction et reprise 083, campagne complète avec séparation des collègues, reconduction des vœux N → N+1, schéma) + 11 tests unitaires dans `edt_contraintes_etab.rs` et `edt_voeux.rs`.
- `ent-auth` : `edt_t6_modeles_par_defaut`. `ent-api` : 15 spécifications ajoutées à `domaine_edt` de la matrice de séparation, `edt_t6.rs` ajouté à l'inventaire des routes.
- **Exécution locale** : la compilation de `ent-db` en mode test dépasse la mémoire de la machine (≈ 14 Go). Les 5 scénarios Postgres ont été exécutés **tels quels** par une coque d'intégration locale non versée (bibliothèque non test) : 5 verts sur PostgreSQL 16, migrations 450, 451, 456 rejouées sur la base complète. Les tests unitaires, `tests_rls.rs`, le registre, la matrice de séparation et `ent-auth` sont vérifiés par `cargo check` seulement (voir ci-dessous) : **à confirmer par la CI**.

## Limites et reports (honnêtes)
- **Aucun écran** : contraintes d'établissement, campagnes, dépôt et arbitrage des vœux ne sont accessibles que par l'API (écrans prévus en T12e). Le lot n'est pas utilisable par un établissement en l'état.
- Pas d'ordonnanceur : la relance « automatique avant la clôture » et l'invitation passent par l'événement ; le message (socle 8) n'est pas encore écrit.
- Les codes de créneau des vœux ne sont pas vérifiés contre la grille ; les demi-journées sont des codes, pas des heures (pas de 12 h 30 en dur).
- `satisfaction` et `raison_code` sont posés par la génération (T8b) : seulement lus ici.
- Reprise de 083 : seules les indisponibilités de lieux ; les indisponibilités de professeurs et préférences sont des personnes, à redéclarer comme vœux (comptées dans le rapport de reprise). Le jour libéré d'un temps partiel (socle 6) n'est pas encore lu.
- Hors lot : coût estimé d'un vœu avant arbitrage (EDT-206, T7), vœux en langage courant (IA), équité et budgets (T8), contestation (EDT-213), écran (T12e).
