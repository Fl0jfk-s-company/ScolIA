# Chargeur de démonstration `seed_demo` — palier 1 : socle hors ligne

**Livré :** crate `ent-demo` (aucune base, aucun réseau) et binaire `seed_demo`.
* `seed_demo --verifier <dossier>` : lit les 54 CSV et le `MANIFEST.json` du jeu fictif (`demo/donnees`), contrôle colonnes et effectifs annoncés, doublons d'identifiants, clés étrangères (élève → foyer, lien → élève et responsable) et classe de chaque élève. Sur le jeu du 2026-12-11 : « OK : 54 fichiers, jeu cohérent ».
* `exiger_base_locale` : refuse toute cible qui n'est ni `127.0.0.1`/`localhost`/`::1` ni un labo déclaré (`SCOLA_ENV=lab`), et **toujours** un environnement `prod`/`production` ; teste le piège d'un hôte distant dont l'identifiant ou le chemin évoque `localhost`. `seed_demo --base <url>` n'applique que cette garde.

**Pas encore livré (paliers suivants, un par groupe de fichiers, via les services métier et dans l'ordre de `MAPPING_TABLES.md`) :** écriture en base. Établissement, année, classes, matières, salles ; personnels et comptes (mot de passe haché Argon2id, TOTP à enrôler) ; élèves, foyers, responsables, liens, inscriptions ; EDT par publication ; notes ; assiduité, discipline, santé ; messagerie, agenda ; facturation par le moteur ; règlements. Les fichiers dont le lot n'est pas versé (compta, paie, CDI, mandats SEPA, IA) restent ignorés tant que leurs tables manquent.

## Palier 2 : socle établissement en base

`seed_demo --charger <dossier> --base <url>` (garde « local ou labo » d'abord) écrit, par les services métier, l'établissement (identifiant du jeu), son administrateur (`admin-<8 car.>@demo.scolia.invalid`, mot de passe du jeu haché par `ent-auth`), l'année scolaire en préparation, un site « principal », 17 matières, 39 salles et 26 classes. **Rejouable** : un second passage ne crée rien. Essayé sur le jeu réel du 2026-12-11 : `matieres: 17, salles: 39, classes: 26`, puis `0, 0, 0`.

**Palier 3 :** les trois trimestres du jeu deviennent les périodes de l'année (rendus contigus : le week-end entre deux trimestres est absorbé par le premier), puis l'année est ouverte (courante). **Palier 4 :** les 82 comptes de connexion du personnel (fichier 14) sont créés avec leur rôle (`agent` → `personnel`) ; rejouable. Sur le jeu réel : 17 matières, 39 salles, 26 classes, 3 périodes, année ouverte, 82 comptes ; second passage : rien de nouveau.

Reste (paliers suivants) : fiches agents et engagements du personnel (le compte existe, pas encore la fiche d'agent), élèves, foyers, responsables, liens et leurs comptes (élèves et familles), inscriptions, EDT, notes, assiduité, discipline, santé, messagerie, agenda, facturation par le moteur, règlements.

**Palier 5 :** les 632 élèves (fichier 11), le numéro interne du jeu servant de numéro de badge et de clé de rejeu, **inscrits dans leur classe du référentiel** à la date d'entrée (l'effectif des classes n'est plus à zéro : points M1 de la répétition). Essayé sur le jeu réel : 632 créés, 1A = 23, 1B = 24… ; second passage : 0.

**Palier 6 :** 561 foyers, 1 090 comptes famille (rôle parent), 1 230 liens responsable ↔ élève (droits : notes et vie scolaire = responsable légal ; justification et sorties = autorité parentale ; payeur à 100 %) et 599 comptes élèves rattachés à leur fiche : l'accueil famille voit donc ses enfants (point B7). Rejouable : si le premier compte famille existe, le palier est ignoré. Essayé sur le jeu réel (≈ 75 s en développement).

**Palier 7 (comptabilité) :** rôle « Comptable (démo) » (8 droits : comptabilité lire, saisir, valider, paramétrer, exporter ; budget lire, préparer, voter), attribué aux comptes compta, direction, admin et à l'administrateur du chargeur ; entité comptable « OGEC Sainte-Aurore (fictif) » ; exercice 2026-09-01 → 2027-08-31 ; ajout des comptes manquants. **Constat :** le plan livré n'accepte un compte que s'il prolonge un compte existant. Sur les 6 comptes du jeu, `215400` et `741100` passent ; **`218100`, `442100`, `613000` et `622000` sont refusés (aucun compte parent)** et le chargeur les signale sans les forcer. À trancher : ajouter ces racines au plan livré (lot CG), ou renuméroter le jeu (`45_compta_ecritures`) sur des comptes existants.

## À ajouter aux paliers suivants (répétition à blanc du 2026-12-11)
1. **Inscrire les élèves dans les classes du référentiel** (sinon l'effectif est à zéro), pas seulement le code de classe texte (M1).
2. **Rattacher comptes famille, responsables, élèves et foyers** par les services `individu` / liens (B7).
3. **Rôles paramétrables** créés puis attribués : Comptable, santé, paie, RGPD/DPO (B5) ; entité comptable, exercice 2026 et les 6 comptes manquants (215400, 218100, 442100, 613000, 622000, 741100).
4. **Activer le module santé** par la demande, l'attestation puis le cercle (B6).
5. **Publier l'EDT** puis générer les séances (M5).
6. Facturation par le moteur, règlements et rejets, écritures rejouées.

## Palier 8a : module santé

`charger_sante` : rôle « Santé (démo) » (admin : demande, activation, cercle) et « DPO (démo) » (la déléguée à la protection des données atteste l'avis favorable N-1), l'infirmière scolaire entre dans le cercle de soins, puis activation N-1. Rejouable (déjà en N-1 : rien). Constat B6 de la répétition à blanc traité.

## Palier 9 : enseignements

`charger_enseignements` : 248 cours (classe × matière, fichier 08) et le service du professeur, avec le professeur principal. Rejouable.

## Reste à coder

Groupes de spécialités (08b, 13), grille horaire, emploi du temps publié (06), rôles paie et RGPD, puis les fichiers de vie scolaire.

## Palier 10 : grille horaire et emploi du temps publié

`charger_edt` : rôle « EDT (démo) » (gérer, publier, forcer l'effet), grille horaire du jeu (M1…S4, horaires du fichier 06), version « EDT de démonstration 2026-2027 », 618 placements de classes (le fichier 06 compte 708 créneaux), publication. Rejouable (version déjà publiée : rien ; version restée en brouillon : republiée).

**Constat** : malgré le forçage motivé demandé au début de l'année, les 17 784 séances générées commencent au lendemain de l'exécution (2026-12-15) et non à la rentrée : le moteur ne génère pas de séances dans le passé. Les données d'historique du jeu qui visent une séance passée (appel, absences datées avant le chargement) ne pourront donc pas s'y rattacher telles quelles ; à traiter au palier de la vie scolaire (rattachement par date ou chargement via les services d'appel).



## Palier 11 : groupes de spécialités

`charger_groupes` (à lancer avant `charger_edt`) : 18 groupes d'enseignement (niveau|code, fichier 08b) avec leurs classes d'origine (celles du même niveau : un cours de groupe sans classe d'origine est un bloquant de publication, `cours_sans_classe`), 354 membres dès le début de l'année (fichier 13, via le numéro interne des élèves), un cours par groupe et son professeur. `charger_edt` pose alors les 708 créneaux du fichier 06 (618 classes + 90 groupes). Rejouable (tout à zéro au second passage).

## Palier 12 : rôle paie et RH

`charger_roles_paie` : rôle « Paie et RH (démo) » (16 droits RH et paie, aucun profil ne les a par défaut, D-017) attribué à la gestionnaire RH et paie, à la cheffe d'établissement et à l'admin. Rejouable. Pas de rôle RGPD dédié : la déléguée à la protection des données a déjà son rôle « DPO (démo) » (palier 8a). Les données de paie (fichiers 50 à 52) et la vie scolaire (notes, absences, discipline, messagerie, facturation) restent à charger.

## Parcours de démo rejoués dans la CI (2026-12-19)

**Objectif** : une régression de démo casse la CI au lieu d'être découverte à la répétition. `crates/ent-demo/tests/parcours_demo.rs` charge le jeu avec le binaire `seed_demo` (donc avec **tous** ses paliers, y compris ceux versés plus tard) dans une base PostgreSQL jetable (`parcours_demo_test_<hasard>`, créée et supprimée par le test sur le serveur local de `ENT_DATABASE_URL`), démarre le routeur réel d'`ent-api` en process, connecte 15 comptes de rôle (direction, CPE, professeur principal de 3B, professeur principal de 6A, secrétariat, familles de Tom, Delacroix et Marchetti, élève de Tom, comptable, gestionnaire de paie, infirmière, CDI, administrateur, DPO) par `POST /auth/login`, puis ouvre leurs écrans clés (`GET`). Trois niveaux d'attente, un par ligne de `scenarios()` :

| Attente | Sens |
|---|---|
| `Plein` | 200 et au moins une donnée (le palier du chargeur est versé) ; un `.verifie(..)` contrôle la donnée plantée (effectifs = jeu, Tom en 3B, Alix 6A + Noé 4C, fratrie Marchetti à 3 enfants, entité « OGEC Sainte-Aurore », rôles Comptable/Santé/DPO/EDT/Paie, module santé N-1…) |
| `Accessible` | 200 sans erreur d'accès ni 5xx, vide toléré : le palier n'est pas encore versé (assiduité, discipline, facturation, passages de santé, CDI, communication) |
| `Refuse` | 401, 403, 404 ou 409 `motif_requis` : les pièges voulus (un élève ne voit jamais la santé ni un autre élève, un professeur d'une autre classe n'ouvre pas Tom, la famille n'a ni liste d'élèves ni comptabilité, le secrétariat ne voit ni santé ni compta…). Un 200 est une fuite de droits |

**Quand un palier du chargeur est versé** : passer ses écrans de `Accessible` à `Plein` et ajouter un `.verifie(..)` sur la donnée plantée (par exemple 14 absences non justifiées de Tom, 2 rejets SEPA, 3 incidents de Maxime Roussel). Le test énumère **tous** les écarts avant d'échouer.

**Jeu** : par défaut `tests/donnees_parcours` (jeu réduit : tout le personnel, les classes, l'EDT et les groupes, mais 67 élèves seulement : les 15 personas et 2 par classe ; 269 comptes), produit par `scripts/extraire_jeu_ci.py <demo/donnees> <sortie>` (à relancer quand le jeu complet change ; contrôlé par `seed_demo --verifier`). `ENT_DEMO_DONNEES=<dossier>` rejoue la même suite sur le jeu complet (632 élèves, environ 4 min de chargement). Durée mesurée en local, build de développement, 4 cœurs : environ 95 s dont 65 s de chargement (hachage Argon2id des 269 comptes). Le test est un test `nextest` ordinaire : il tourne dans les tranches `tests-labo` de `ent-rust.yml`, sans job ni service de plus, et ne touche pas la base partagée des autres tests.

**Limites connues** : aucun écran daté n'est exigé « plein » (EDT de la semaine, appels du jour) car les séances générées dépendent du jour d'exécution et des vacances ; `/eleves/liste` et `/personnels/annuaire` sont paginés à 50 ; la connexion web à double facteur (TOTP) n'est pas rejouée (c'est la connexion API par mot de passe) ; les écrans web (Leptos, rendu navigateur) ne sont pas couverts.

## Palier 13 : modules récents (bourses, CDI) et contrôles hors ligne (2026-12-19)

Le générateur (hors dépôt, dossier `demo/generateur` du projet) produit désormais, après les fichiers 01 à 74 (inchangés à graine égale), les fichiers des modules récents : examens (80 à 82), CPGE (75 à 75g), bourses (85 à 85d), conseils de classe (18b à 18e), CDI comptoir (61b à 61f), IA (90 à 90d), notes de frais (91 à 91c), régies (92 à 92c) et premier degré (95 à 95h). `verifier_demo.py` passe de 31 à 94 contrôles (3 jours de référence testés).

Dans le chargeur (`crates/ent-demo/src/charger_modules.rs`) :

- `controler_modules` (appelé par `controler`, donc par `seed_demo --verifier` et `--charger`) : clés étrangères vers les élèves, cohérence des dossiers de bourse (échelon, montant et mode si et seulement si accordée ; motif d'un refus), épreuves ↔ sessions, exemplaires ↔ notices et ouvrages, premier degré ↔ classes et foyers, régisseur ≠ suppléant. Un fichier absent est ignoré.
- `charger_bourses` : rôle « Bourses (démo) », campagne de l'année, 43 dossiers avec leurs gestes (instruction, accord, refus, annulation) par les services du lot B0. Rejouable.
- `charger_cdi` : rôle « CDI (démo) », une localisation par genre, 20 notices, 120 exemplaires (autant que d'ouvrages portant le titre). Prêts, cartes et réservations ne sont pas chargés ici (ils passent par le comptoir). Rejouable.

**Non branché en base** (fichiers prêts, contrôlés hors ligne seulement) : examens, CPGE, conseils de classe, IA, notes de frais, régies et premier degré. Raisons : tables absentes de `ENT` (notes de frais, régies, premier degré, journal IA) ou services à brancher avec leurs droits propres (examens, CPGE, conseils). Le chargement en base de `charger_bourses` et `charger_cdi` n'a **pas** été exécuté contre une vraie base dans cette livraison (pas de PostgreSQL local) : à lancer sur un labo (`SCOLA_ENV=lab`) avant de s'y fier.
