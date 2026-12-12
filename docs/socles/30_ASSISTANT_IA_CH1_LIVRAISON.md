# Socle 30 (assistant IA), lot CH1 : contrat et registre du cœur IA (livraison)

**Date :** 2026-12-11. **Branche :** `claude/project-thread-325quw`, partie de `ENT`. **Migration :** 2600 (plage 2600–2619). `MIGRATION_TAG` inchangé (6434). **Conception :** `docs/socles/30_ASSISTANT_IA.md` §26–28 (sur l'étiquette `archive/ent-socle-30-31-conception`) et `IA_COEUR.md` §4–5.

## Ce qui change
- **Crate `ent-ia`** (pure : dépend seulement de `ent-auth`, aucun réseau ni base) : types du contrat (`Capacite`, `Genre`, `Sensibilite` C0–C4, `NiveauConfirmation` N1–N3, `PorteeCible`, `Profil`, `ClasseTraitement`), **registre statique** compilé, **tâches** typées, **politique** `decider` (coupe-circuit, droits, ouverture, plafond, quota, repli sans modèle).
- Gardes (tests) : aucune capacité sans droit ; commande sans simulation, confirmation ni réversibilité refusée ; lecture sans champ de commande ; C4 jamais au registre ; C3 seulement avec `ia.donnees_sensibles` et classe « sensible » ; commande sur C3 fermée à l'IA ; au plus 50 éléments par commande ; une tâche n'appelle jamais une commande fermée à l'IA ; la confirmation ne fait que monter ; **aucune dépendance ni usage réseau** dans le crate (test sur les sources).
- Registre : seulement les capacités de l'assistant lui-même (`assistant.etat.lire`, `assistant.journal.resumer`, commande `assistant.desactiver` fermée à l'IA). Le socle 30 n'ajoute aucune capacité sur les données d'un autre socle : chaque socle déclare les siennes dans son lot.
- **Quatre droits D-017** : `ia.utiliser` (tout le personnel, ni familles ni élèves), `ia.parametrer` (administration), `ia.journal.lire` (administration, direction), `ia.donnees_sensibles` (personne par défaut). Aucune inclusion par un droit voisin. Numéro de migration 2610 libéré (catalogue dans le code).
- **Migration 2600** : `ent_ia_reglage` (une ligne par établissement, **`actif = false` par défaut** : coupe-circuit), `ent_ia_fournisseur_autorise` (un seul en vigueur par classe, aucune clé), `ent_ia_tache_ouverte`, `ent_ia_ouverture`, `ent_ia_langue`. RLS, clés composites, aucune colonne JSON, tableau ni BYTEA. Colonne `public` du §26.5 nommée `public_vise` (éviter le nom du schéma). Registre des tables : 5 lignes (domaine `conformite`) ; compteur RLS +5.
- **Dépôt `ent-db/ia_repo.rs`** : `ia_reglage`, `ia_parametrer`, `ia_desactiver` (coupe-circuit instantané, rien n'est effacé, redemander est sans effet), `ia_tache_ouvrir`, et la porte `ia_decider` qui relit les droits de la personne à l'instant et applique la politique. Chaque changement laisse une trace dans `ent_journal_modif` (domaine `ia`, sans contenu).

## Décision de Florian (2026-12-11, Q-IA2)
Fournisseur de modèle : **Mistral, en direct via son API**, géré par Florian ; aucun choix laissé à l'établissement. `ent_ia::FOURNISSEURS_AUTORISES = ["mistral"]` (liste blanche du code). La table `ent_ia_fournisseur_autorise` garde la classe et le modèle ; l'adaptateur Mistral et la clé d'exploitation viennent au lot CH8.

## Vérifications
- `ent-ia` : 19 tests verts ; `ent-auth` : 70 tests verts (dont `ch1_droits_ia_usage_seulement`). `cargo check -p ent-db` passe.
- Migration appliquée deux fois sur PostgreSQL 16 local (idempotente) et 20 situations d'insertion vérifiées à la main (acceptées ou refusées comme attendu).
- `tests_ia_ch1` (3 tests, feature `labo`) : **non exécutés en local** (la compilation de la crate de tests d'`ent-db` dépasse la mémoire), ils tournent en CI.
- `Cargo.lock` des deux espaces de travail mis à jour (`--locked` vérifié pour `web`).

## Suite
CH2 (journal IA, migrations 2601/2604), CH3 (brouillons et cartes), CH4 (orchestrateur sans modèle, copilote rebranché ; dépend de CH0, PR 323). Les routes `/ia/*` viennent avec CH4 ; plafonds et quotas réels (compteurs) avec CH11 (ici « non atteints »).
