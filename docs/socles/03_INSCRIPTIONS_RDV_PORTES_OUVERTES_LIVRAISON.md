# Rendez-vous d'inscription et portes ouvertes — état au 2026-12-24 (en pause, non vérifié)

Branche `claude/rdv-inscription-portes-ouvertes`, partie de `ENT` (cbb7e1e). Aucune PR.

## Écrit
- Base : migration `6471` (créneaux, rendez-vous, portes ouvertes, liens secrets, file d'envoi ; RLS).
- Serveur : `ent-db` (`accueil_public`, `rdv_inscription`, `portes_ouvertes`), routes `ent-api/src/accueil_public.rs`,
  débit borné (`anti_abus.rs`), tâches d'envoi et de reconfirmation (`ent-api` et `ent-web-server`).
- Web : pages publiques `/web/rendez-vous-inscription` et `/web/portes-ouvertes`, écrans équipe
  `/web/inscriptions/rendez-vous` et `/web/portes-ouvertes-equipe`, menu.
- Mobile : module « Visites et rendez-vous » (Android, iOS), contrat `routes.d/accueil_visites.txt`.
- Tests : `ent-db/src/tests_accueil_public.rs` (les deux parcours de bout en bout).

## Choix
- Créneaux internes, sans Google Agenda (§10.3). PAP non demandé avant l'admission (§15.2).
- La réservation exige l'adresse vérifiée par le code de préinscription : la réservation est donc confirmée aussitôt
  (pas de réservation provisoire de 2 h).
- Le rendez-vous se rattache au dossier existant. « Dossier obligatoire » est réglable par direction, coché par défaut.
- Droits existants seulement : `inscriptions.gerer`, et `accueil.visiteurs` pour le jour J.

## Vérifié / non vérifié
- `cargo check -p ent-db` a réussi (avant l'ajout des tests et du branchement API).
- `cargo fmt` non appliqué : le lancer avec la version épinglée (Rust 1.99.0, `scripts/formatage-backend.sh`), la version
  `stable` du conteneur reformate tout le dépôt.
- **Jamais compilé** : `ent-api`, `ent-web-server`, `ent-web-api`, `ent-web-app`, Android, iOS (pas de Swift ici).
- **Jamais exécuté** : les tests. La compilation des tests d'`ent-db` est tuée faute de mémoire (15 Go, sans swap),
  même en `-j 1` sans informations de débogage : ajouter du swap ou passer par le portier.
- Migration 6471 jamais appliquée sur une base neuve.

## Reste
1. Compiler serveur et web, lancer les tests, `clippy`, gardes statiques (isolation SQL, registre des tables,
   périmètre de reprise `ent-reprise`, registre des modules mobiles).
2. Purge des visiteurs et rendez-vous anciens (durée de conservation à fixer).
3. Rattachement des visites à l'entonnoir de contacts (INS-20, INS-23), non traité.
