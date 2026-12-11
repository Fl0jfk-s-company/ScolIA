# Chargeur de démonstration `seed_demo` — palier 1 : socle hors ligne

**Livré :** crate `ent-demo` (aucune base, aucun réseau) et binaire `seed_demo`.
* `seed_demo --verifier <dossier>` : lit les 54 CSV et le `MANIFEST.json` du jeu fictif (`demo/donnees`), contrôle colonnes et effectifs annoncés, doublons d'identifiants, clés étrangères (élève → foyer, lien → élève et responsable) et classe de chaque élève. Sur le jeu du 2026-12-11 : « OK : 54 fichiers, jeu cohérent ».
* `exiger_base_locale` : refuse toute cible qui n'est ni `127.0.0.1`/`localhost`/`::1` ni un labo déclaré (`SCOLA_ENV=lab`), et **toujours** un environnement `prod`/`production` ; teste le piège d'un hôte distant dont l'identifiant ou le chemin évoque `localhost`. `seed_demo --base <url>` n'applique que cette garde.

**Pas encore livré (paliers suivants, un par groupe de fichiers, via les services métier et dans l'ordre de `MAPPING_TABLES.md`) :** écriture en base. Établissement, année, classes, matières, salles ; personnels et comptes (mot de passe haché Argon2id, TOTP à enrôler) ; élèves, foyers, responsables, liens, inscriptions ; EDT par publication ; notes ; assiduité, discipline, santé ; messagerie, agenda ; facturation par le moteur ; règlements. Les fichiers dont le lot n'est pas versé (compta, paie, CDI, mandats SEPA, IA) restent ignorés tant que leurs tables manquent.

## Palier 2 : socle établissement en base

`seed_demo --charger <dossier> --base <url>` (garde « local ou labo » d'abord) écrit, par les services métier, l'établissement (identifiant du jeu), son administrateur (`admin-<8 car.>@demo.scolia.invalid`, mot de passe du jeu haché par `ent-auth`), l'année scolaire en préparation, un site « principal », 17 matières, 39 salles et 26 classes. **Rejouable** : un second passage ne crée rien. Essayé sur le jeu réel du 2026-12-11 : `matieres: 17, salles: 39, classes: 26`, puis `0, 0, 0`.

Reste (paliers suivants) : périodes et ouverture de l'année (l'ouverture exige les périodes), personnels et comptes, élèves, foyers, responsables, liens, inscriptions, EDT, notes, assiduité, discipline, santé, messagerie, agenda, facturation par le moteur, règlements.
