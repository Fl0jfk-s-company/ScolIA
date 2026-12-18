# Socle 36, lot SO0 « correctifs urgents » : livraison

Date : 2026-12-05. Branche `claude/project-thread-odffc1`, partie d'`origin/ENT`. Conception : `36_SUIVI_SOCIAL.md` (§2.2, §15, §16, §23 MIG-1 à MIG-3, §24), reprise de la branche `ent-socle-35-36-conception` avec `PERSONAS_36.md`. Migration **2720** (plage 2720–2739). `MIGRATION_TAG` inchangé.

## 1. Recalage sur la tête d'ENT

La conception date du 11-11. Des défauts étaient déjà fermés par des lots postérieurs et ne sont pas retouchés :

| Défaut | État sur ENT avant SO0 | Par |
|---|---|---|
| DSOC-01 direction et administrateur ont `psy.*` | **déjà corrigé** : `psy.lire`/`psy.saisir` au seul psychologue | socle 34, S0 (SD-01) |
| DSOC-02 courrier avec pièce jointe | pièce jointe déjà retirée ; **l'envoi par courriel lui-même reste** (corrigé ici) | socle 8, N0a |
| DSOC-05 trace « fail-open » | **déjà corrigé** : `tracer_acces_sensible` refuse l'accès si l'écriture échoue ; lecture du journal réservée au cercle concerné | audit D-01, 34 S0 (M3) |

## 2. Ce que SO0 corrige

| Défaut | Correction | Où |
|---|---|---|
| **DSOC-02** courrier d'orientation par courriel | la route `POST /eleves/{id}/dossier-psy/courrier/envoyer` répond **410** ; la fonction d'envoi du service est supprimée (semis, labo et test N0a retirés). Reste le téléchargement authentifié du PDF (psychologue ; famille autorisée si dossier signalé) | `routes.rs`, `service.rs` |
| **DSOC-03** parents : un lien actif suffisait | `ent_sui_famille_autorisee` (2720, même règle que la santé) : lien actif **avec autorité parentale**, aucune interdiction en cours, élève **mineur** ; appliquée au dossier, aux entretiens, aux rendez-vous et au courrier PDF | 2720, `service.rs::famille_autorisee_psy` |
| **DSOC-04** événements bavards | charges des événements `psy.*` **vides** (ni nature, ni jour, ni heures, ni durée, ni drapeau) | `service.rs` |
| **DSOC-06** contenu clinique en base principale (gel) | notes d'entretien, note du dossier, note interne du rendez-vous **refusées** (plan du domaine) et **bloquées en base** (déclencheur) ; le contenu hérité reste lisible du seul psychologue ; le dossier n'écrase plus la note héritée | `psy.rs`, `psy_repo.rs`, 2720 |
| **DSOC-07** dossier écrasé | `ent_psy_dossier_instantane` : chaque écriture est figée en ajout seul, contenu scellé copié tel quel (même clé et même AAD que `ent_psy_dossier`), ligne courante reprise à la pose | 2720 |
| **DSOC-08** le psychologue lit tout le dossier et le journal | `dossier.lire` et `journal.lire` retirés du modèle « psy » ; il garde `suivi.eleve`, `psy.*`, `referentiel.lire` | `actions.rs` |
| **DSOC-09** tables psy dans l'export de portabilité | `.export()` retiré sur `ent_psy_dossier`, `ent_psy_entretien`, `ent_psy_rdv` ; instantané déclaré sans export | `registre_donnees.rs` |
| **DSOC-10** clés étrangères non composites | références simples à `ent_eleve` et `ent_user` remplacées par `(etablissement_id, eleve_id)` ; colonnes d'auteur conservées sans référence | 2720 |

## 3. Reste pour les lots suivants

DSOC-11 (service social, information préoccupante, cellule, fonds social : SO2, SO6, SO7), DSOC-12 (nature « crise » : SO5), DSOC-06 côté cabinet (SO8), journal `ent_sui_acces` et clés « protection », « suivi » (SO1). Le bouton « envoyer par courriel » de l'ancienne interface `ui.rs` affiche l'erreur 410 jusqu'à son remplacement (F-001).

## 4. Choix par défaut, à relire

1. **Notes gelées, pas détruites** : les notes déjà écrites restent lisibles du seul psychologue ; la destruction ou le transfert au cabinet est une décision du psychologue (MIG-5, SO8).
2. **Rendez-vous** : seul le champ « note interne » est gelé ; le motif (coordination) reste jusqu'à SO4.
3. **Axes de suivi et contacts** restent saisissables (ils nourrissent le courrier d'orientation) ; ils quitteront la base principale avec le cabinet.
4. **Références au compte auteur** : retirées plutôt que rendues composites (la table des comptes n'est pas portée par établissement) ; la colonne reste.

## 5. Tests

`crates/ent-db/src/tests_suivi_so0.rs` (feature `labo`) : aucun profil hors psychologue ne lit ni n'écrit le suivi ; le psychologue sans dossier ni journal ; parent sans autorité, parent visé par une interdiction (levée : l'accès revient), parents d'un élève majeur ; événements muets ; instantanés en ajout seul ; gel des notes par le service et par la base ; clé composite ; registre sans export. Tests unitaires du gel dans `domain-eleve/src/psy.rs`.
