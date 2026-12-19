# Socle 44, lot M1 — livraison (2026-12-05)

**Statut : implémenté et testé en local, non versé** (branche locale `claude/voyages-v6a`, empilée sur la pile voyages ; aucune PR). Conception : `docs/socles/44_MATERIEL.md` (rédigée par le fil 14, à valider par Florian).

## Livré
- **Migration 4400** `materiel_m1` : `ent_materiel_bien`, `ent_materiel_pret` (un seul prêt ouvert par bien, emprunteur élève OU agent), `ent_materiel_journal` et `ent_materiel_intervention_suivi` en ajout seul, `ent_materiel_intervention`. RLS posée, additive. Numéro sous 6434 : `MIGRATION_TAG` inchangé.
- **`ent-db/src/materiel_m1.rs`** : inventaire, changement d'état (réparation, perte, réforme, version obligatoire), prêt, retour (constatation d'état, jamais une facture), liste des prêts avec retards (listés, jamais notifiés), « mes prêts », ouverture d'une demande (bien ou lieu, pas de doublon sur un bien déjà signalé), file triée urgence puis ancienneté, suivi (transitions admises, refus motivé).
- **`ent-api/src/materiel.rs`** : `/materiel/biens`, `/materiel/biens/{id}/etat`, `/materiel/prets`, `/materiel/prets/{id}/retour`, `/materiel/mes-prets`, `/materiel/interventions`, `/materiel/interventions/{id}/suivi`.
- Registre des données (5 tables), registre de fusion des élèves (`ent_materiel_pret`, domaine « Matériel et prêts »), compteur RLS (+5), `MIGRATIONS.md`.

## Droits
Aucune nouvelle action de catalogue (les tests d'`ent-auth` repèrent le catalogue par position et plusieurs fils y ajoutent des droits) : gérer = `agenda.lieux.gerer`, signaler = `agenda.lieux.lire`. À remplacer par `materiel.*` quand Q-M1 sera tranchée.

## Testé (local, base `ent_ci_test`)
`tests_materiel_m1` (2 tests d'intégration : inventaire, prêts, retards, retour, réforme, ajout seul du journal ; signalement, doublons, suivi, droits) + 2 tests purs ; `registre_donnees`, `rls_politiques_presentes_et_forcees`, `domain-eleve` (380) ; clippy `-D warnings` sur ent-db, ent-api, domain-eleve.

## Reste (lots M2 à M6, voir conception §10)
Écrans web, réservation de matériel mobile, import de l'inventaire, tableau de bord, mobile ; tâche de restitution au départ d'un élève ; actions de catalogue propres.
