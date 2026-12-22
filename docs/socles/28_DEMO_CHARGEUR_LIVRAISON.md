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

## Paliers 13 à 15 : comptabilité, contrats et bulletins de paie (répétition du 2026-12-19)

* **Palier 13 `charger_compta_donnees`** : 12 fournisseurs (fichier 41), budget 2026-2027 proposé puis voté (fichier 44, 15 lignes), écritures du fichier 45 saisies en brouillard puis validées quand le jeu les donne validées. Le rôle « Comptable (démo) » reçoit aussi les droits fournisseurs, factures fournisseurs, paiements fournisseurs et achats. **Constat** : seules 4 écritures sur 97 passent. Le journal `BQ` du jeu s'appelle `BQ1` sur ENT (mappé) ; les journaux de ventes et de paie refusent l'opération diverse (repli sur `OD`) ; toute ligne sur un compte collectif (411, 401) exige un tiers, et un tiers « famille » est interdit en opération diverse (R-CG12). Ces écritures doivent venir de la facturation, des factures fournisseurs et du journal de paie, pas d'une saisie.
* **Palier 14 `charger_paie_contrats`** : employeur « OGEC Sainte-Aurore (fictif) », 24 salariés enrôlés (NIR fictif de forme valide, matricule `DEMO-nnn`), contrats préparés par l'administrateur et **signés par la direction**. Durée hebdomadaire proratisée à la quotité (35 h x quotité), sinon un temps partiel passe sous le SMIC horaire. Le « CDD de remplacement » est chargé en CDD d'accroissement temporaire (le salarié remplacé n'est pas dans le jeu).
* **Palier 15 `charger_paie_bulletins`** : référentiel national **illustratif** (`paie_referentiel.rs`, valeurs d'essai du lot RH12b, jamais celles du droit) saisi par « Équipe paie A » et validé par « Équipe paie B », paramètres de l'employeur saisis par la gestionnaire et validés par la direction, rémunération et profil de cotisation de chaque contrat, puis calcul et validation de septembre, octobre et novembre (72 bulletins). Les bulletins sont **recalculés** par le moteur, pas copiés du fichier 51. Les salaires du fichier 50 sous le minimum conventionnel illustratif (a1 : 1 825 €, b2 : 2 100 €) sont relevés à ce minimum (anomalie bloquante sinon). `paie_parametre_saisir` et `paie_parametre_valider` (`ent-db`) deviennent publics : il n'existe pas encore de console plateforme pour le référentiel national.
* Ordre dans `seed_demo` : rôles paie (palier 12) avant contrats et bulletins.

* **Palier 16 `charger_achats_fournisseurs`** : compte émetteur, contact puis IBAN fictif de forme valide proposé, contre-appel et validation par la comptable (11 fournisseurs ; NetPropre garde son IBAN en attente), 48 factures déposées, écart accepté avec motif (une facture sans commande n'est jamais « rapprochable »), bon à payer par la comptable puis la direction. Les 48 écritures d'achats (journal `HA`) sont produites par le moteur, plus par la saisie : les journaux `VT`, `HA` et `PA` du fichier 45 ne sont plus saisis. Le journal de paie des trois mois est transmis à la comptabilité en brouillard. Les IBAN du fichier 41 (33 caractères) ne sont pas des IBAN français : remplacés. Les paiements (lots) attendent la fin de la carence de l'IBAN (R-CG26).
* **Relecture des bulletins** : `ContexteControle::rejeu` — la relecture d'un bulletin conservé ne signale plus « minimum conventionnel absent » (le référentiel conservé ne contient que les valeurs lues par le calcul).
* **Copilote** : « 3e » (niveau) lit les classes du niveau (3A, 3B…) pour les absences à traiter ; pour l'effectif, il demande la classe.
* **Copilote, seuil** : « plus de 10 absences » filtre strictement (> 10) ; « au moins 10 » vaut ≥ 10 ; la réponse rappelle le seuil.

## Palier 17 : variables de paie, absences sans solde, décembre en préparation (2026-12-19)

`charger_paie_mois`, appelé en fin de `charger_paie_bulletins`, remplace le calcul « sans variable » des trois mois clos par le **flux réel** :
* **Engagements** : le compte du personnel crée un engagement « employeur inconnu / à préciser » daté du jour du chargement. Les 24 salariés de l'OGEC reçoivent un engagement `organisme_gestion` (nature du fichier 07, quotité du fichier 50) **daté de la rentrée** ; l'ancien est annulé (`corriger_engagement`), jamais supprimé. Sans cela, une absence d'octobre ou de novembre ne rencontre aucun engagement et suit le circuit de l'État (aucun élément de paie).
* **Absences sans solde** (générateur) : Joël Fabien 2 j le 12 et 13 octobre, Mélanie Couturier 3 j du 3 au 5 novembre, Karim Ouedraogo 8 j du 16 au 25 novembre. Nature `convenance` (liée au traitement « non rémunérée », règle `jours_ouvres`, maintien `aucun`), déclarées par la direction, **confirmées par l'agent** (une absence déclarée par un tiers reste « signalée »), validées par la direction.
* Pour septembre, octobre et novembre : éléments de paie préparés, période ouverte, variables importées et validées, période arrêtée par la direction, paie calculée par la gestionnaire, validée par la direction, journal transmis en brouillard. Les bulletins d'octobre (Joël) et de novembre (Mélanie, Karim) portent la retenue (brut de Karim en novembre : 2 850,00 € → 1 764,27 €, retenue au jour ouvré du calendrier de l'établissement, non au 21,67 du générateur : les bulletins du fichier 51 ne sont pas une référence).
* **Décembre** : période ouverte, trois primes (gestionnaire 150 €, Karim Ouedraogo 80 €, Nadia Berthier 80 €) **décidées par la direction** puis posées **en brouillon** par la gestionnaire (« primes à valider »). La prime de 400 € de la cheffe d'établissement n'est **pas** chargée : on ne décide pas de sa propre rémunération. La période reste ouverte.
* Rejouable : une période déjà ouverte n'est pas reprise (6 variables, 3 absences, rien de plus au second passage) ; le calcul d'un mois déjà fait est refusé et signalé dans les refus, comme avant.
* **Constat** : la fiche d'agent et l'engagement des 59 autres comptes du personnel restent « à préciser » (hors paie).
Vérifié sur PostgreSQL 16 local (jeu du 2026-12-11) : 72 bulletins validés, 3 éléments de paie (2, 3 et 8 jours), 6 variables.
## Calendrier et séances passées (2026-12-19)

**Constat corrigé.** Le palier 10 disait publier l'EDT « à partir du début de l'année » : en réalité le moteur d'EDT ramène la prise d'effet au jour du chargement (le forçage motivé n'autorise que « aujourd'hui », jamais le passé), et la version « reprise » qu'il ouvre pour le passé est vide, faute de créneaux historiques. Le jeu n'avait donc aucune séance avant le jour du chargement, et aucun jour de vacances : des séances (donc des appels) tombaient pendant les congés.

* `charger_calendrier` (à lancer avant `charger_seances_passees`) : les suites de jours fermés du fichier `02b_calendrier` deviennent des périodes `vacances` (trois jours de semaine ou plus) ou `ferie`, par `ref_creer_vacances` (le référentiel que lit le moteur de séances ; le week-end est déjà fermé par la grille). Libellés préfixés « (démo) ». Sur le jeu : 5 périodes (Toussaint, 11 novembre, Noël, février, printemps). Rejouable.
* `charger_seances_passees` (après `charger_edt` et `charger_calendrier`) : sans toucher au moteur d'EDT, passe la version « reprise » vide à l'état « remplacée », fait valoir la version publiée dès la rentrée (deux mises à jour ciblées dans la base du jeu, après la garde « local ou labo », d'où une connexion propre à l'URL du chargeur), puis appelle la génération normale `ref_generer_seances` de la rentrée à la veille du jour du chargement, et régénère la suite de l'année (les séances posées pendant les vacances sont retirées). Sur le jeu au 2026-12-19 : 9 652 séances passées, rattachées à leur placement, aucune pendant les vacances ; 4 248 séances futures de vacances retirées. Second passage : rien.
* L'assiduité (appels, absences, retards) et le cahier de textes du jeu peuvent s'appuyer sur `ent_edt_seance` dès la rentrée. Les séances passées vont jusqu'à la **veille du jour du chargement** : un jeu régénéré pour une autre date (`--jour`) se charge de la même façon.
* Limite connue : les absences datées d'un jour de vacances du calendrier réel (le générateur du jeu n'en pose pas : il suit son propre calendrier, repris par le palier 13) restent à vérifier par le palier d'assiduité.
* **Palier 15 `charger_facturation_familles`** (fichiers 30 à 35, par le moteur de facturation, après `charger_familles`) : 5 articles (modèles du catalogue livré, qualifiés), 4 717 lignes facturées mois par mois, 2 241 factures émises, 284 avoirs (fratrie et bourse, les lignes négatives du jeu), 2 073 règlements (les 2 prélèvements `rejete` n'encaissent rien), 442 mandats SEPA actifs (IBAN fictif de forme valide), et le scénario de la famille de Tom Garnier : mandat, prélèvement préparé puis exporté, deux rejets (AC04, AM04) traités par le moteur, foyer repassé en paiement manuel. Reste ouvert : 168 factures, 23 582,50 € (jeu : ≈ 23 460 €). **Écarts assumés** (le moteur date les pièces du jour du chargement et verrouille une pièce émise) : numéros `F2026-nnnnnn` et dates d'émission du jour du chargement ; dates des rejets du jour du chargement ; **frais de rejet de 8 € non facturés** (le moteur interdit tout frais de recouvrement à la famille, décision juridique requise) ; pour les 109 foyers dont le jeu laisse une facture ouverte avant une facture réglée, le règlement est porté sur sa facture par le chemin d'encaissement par facture, daté du jour du chargement. Rejouable : un second passage ne crée rien (essayé sur base locale, 21 s). Durée du palier : ≈ 2 min.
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

**Non branché en base** (fichiers prêts, contrôlés hors ligne seulement) : examens, CPGE, conseils de classe, IA, notes de frais, régies et premier degré. Raisons : tables absentes de `ENT` (notes de frais, régies, premier degré, journal IA) ou services à brancher avec leurs droits propres (examens, CPGE, conseils). Le chargement en base de `charger_bourses` et `charger_cdi` a été exécuté ensuite contre un PostgreSQL local (voir le palier 14).

## Palier 14 : examens et conseils de classe, vérification sur une vraie base (2026-12-19)

- `charger_examens` : rôle « Examens (démo) », 7 sessions, 17 épreuves (horaires locaux convertis en UTC, public = classes), 172 inscriptions DNB et bac (options et spécialités ; « confirmée » et « déposée » du jeu sont chargées « saisie » : la confirmation Cyclades est un fichier signé, déposé en séance de démo ; un élève sorti est « retirée » avec motif). Aménagements, placements, surveillances et certifications restent contrôlés hors ligne.
- `charger_conseils` : rôle « Conseils de classe (démo) », 5 types de mention, 52 conseils (T1 et T2) avec président et secrétaire. Un conseil refusé par les règles de dates est signalé sur la sortie d'erreur et ignoré.
- **Vérifié** : `seed_demo --charger` du jeu complet sur un PostgreSQL 16 local (base vide) : 43 dossiers de bourse, 7 sessions, 17 épreuves, 172 inscriptions, 52 conseils, 20 notices et 120 exemplaires ; second passage : rien de nouveau. Test d'intégration `tests/charger_modules_db.rs` (jeu mini, rejeu) pour la CI.
- **Pas chargés** : CPGE et BTS (étudiants hors fiches élèves, trinômes et colloscope : services post-bac à brancher), IA (journal), notes de frais, régies, premier degré (tables absentes de `ENT` ; premier degré une fois la PR 667 versée).

## Palier 15 : CPGE (2026-12-19)

`charger_cpge` : rôle « Post-bac (démo) », unité CPGE, convention universitaire, 64 étudiants (fiches élèves sans classe, badge `CPGE00001`…), inscriptions parallèles (numéro étudiant ; les attestations CVEC, qui sont des documents, ne sont pas chargées), 22 trinômes, colloscope publié (198 colles, colleurs retrouvés par leur compte) et 576 notes de colles. Vérifié sur PostgreSQL 16 local, jeu complet, second passage sans rien recréer. Le générateur veille à ce qu'un trinôme compte 2 ou 3 étudiants (un trinôme d'un seul étudiant est refusé par le service).

Restent : BTS (après la PR 631) et premier degré (après la PR 667).

## Palier 16 : notes, appréciations, conseils T1, absences et retards en base (fichiers 15 à 20, 2026-12-19)

Constat de la répétition profs/familles : le chargeur ne mettait pas en base les évaluations, notes, appréciations, absences et retards. Le module `crates/ent-demo/src/charger_vie.rs` les charge, **chaque palier agissant comme la personne qui le ferait** (connexion avec le compte du fichier 14, puis services métier : droits, historique et événements posés par les services). Tous les paliers sont rejouables (le second passage ne crée rien).

| Palier | Fichiers | Acteur | Service | Résultat sur le jeu complet |
|---|---|---|---|---|
| `charger_notes` | 15, 16 | le professeur de l'évaluation | `eva_v3_creer_evaluation`, `eva_v3_saisir_lot` | 950 évaluations, 22 796 notes (558 absents) |
| `charger_appreciations` | 17 | le professeur qui a évalué l'élève | `eva_v6_saisir` (validée) | T1, FR/MA/HG de chaque élève par défaut ; `SCOLIA_DEMO_APPRECIATIONS=toutes` pour les 6 372 |
| `charger_conseils_t1` | 18 | le professeur principal de la classe | `creer_conseil_eva`, `decider_conseil_eva` | 26 conseils T1, 632 décisions (mention du jeu) |
| `charger_absences_retards` | 19, 20 | la CPE | `declare_absence`, `accepter/refuser_justificatif`, `declarer_retard` | 508 jours d'absence (justifiés, refusés ou à traiter), 478 retards |

Les périodes de notes T1 à T3 sont créées si besoin (même service que le palier 13 de `charger`, sans conflit).

**Limites connues (faits)**
- **Durée** : chaque saisie d'appréciation recalcule les moyennes de la classe (≈ 0,5 s). Le chargement complet prend environ 16 minutes à chaque passage (rejeu compris, car une appréciation déjà écrite est détectée par le refus du service) ; avec `toutes`, environ une heure.
- **Absences** : une absence par élève et par jour (le service ne porte pas d'horaires) ; motifs du jeu ramenés aux motifs de l'ENT (`maladie`, `familial`, `autre`, `appel`). Dates : l'absence porte la date du jeu ; elles doivent viser des jours ouvrés du calendrier du fichier 02b.
- **Décisions de conseil** : réécrites à chaque passage (même contenu). L'orientation et les décisions de passage ne sont pas chargées.
- **Non chargés ici** : cahier de textes, annonces, messages, rendez-vous, agenda (25 à 29), discipline et santé (21 à 24), facturation (30 à 35) : repris par d'autres fils. Le code d'un premier jet (cahier, annonces, messages, facturation par le moteur : articles depuis les modèles, consommations mois par mois, émission, règlements) est conservé dans `/mnt/project-files/demo/code_fils/` pour ces fils.
## Paliers 13 à 15 : comptabilité, contrats et bulletins de paie (répétition du 2026-12-19)

## Palier 16 : communication, CDI (prêts) et voyage (2026-12-19)

* **Palier 16 `charger_achats_fournisseurs`** : compte émetteur, contact puis IBAN fictif de forme valide proposé, contre-appel et validation par la comptable (11 fournisseurs ; NetPropre garde son IBAN en attente), 48 factures déposées, écart accepté avec motif (une facture sans commande n'est jamais « rapprochable »), bon à payer par la comptable puis la direction. Les 48 écritures d'achats (journal `HA`) sont produites par le moteur, plus par la saisie : les journaux `VT`, `HA` et `PA` du fichier 45 ne sont plus saisis. Le journal de paie des trois mois est transmis à la comptabilité en brouillard. Les IBAN du fichier 41 (33 caractères) ne sont pas des IBAN français : remplacés. Les paiements (lots) attendent la fin de la carence de l'IBAN (R-CG26).
* **Relecture des bulletins** : `ContexteControle::rejeu` — la relecture d'un bulletin conservé ne signale plus « minimum conventionnel absent » (le référentiel conservé ne contient que les valeurs lues par le calcul).
* **Copilote** : « 3e » (niveau) lit les classes du niveau (3A, 3B…) pour les absences à traiter ; pour l'effectif, il demande la classe.
* **Copilote, seuil** : « plus de 10 absences » filtre strictement (> 10) ; « au moins 10 » vaut ≥ 10 ; la réponse rappelle le seuil.
Fichiers `charger_communication.rs`, `charger_cdi_prets.rs`, `charger_voyages.rs` ; branchés dans `seed_demo --charger` après les familles. Tout passe par les services, avec le compte de l'auteur du jeu. **Vérifié** sur PostgreSQL 16 local, jeu complet : second passage sans rien recréer.

* **Annonces (26)** : 6, publiées par leur auteur (aperçu puis confirmation) ; auteur sans droit : l'administrateur. « élèves » devient « tous » (pas d'audience élèves). Date de publication non reproduite.
* **Messages (27)** : 4 fils, ouverts par l'expéditeur à propos d'un enfant du responsable (prénom cité, sinon premier lien). État lu/non lu non reproduit.
* **Agenda (29)** : 6 événements publiés vers leur public (aperçu, puis confirmation par empreinte) ; « direction » invite nommément les comptes de direction.
* **Rendez-vous (28)** : 13 sur 14, dates **décalées d'un nombre constant de jours** pour être futures (premier au lendemain du chargement). Le professeur du fichier n'enseigne pas à l'élève (droits refusés) : repli sur le professeur principal de la classe. Un créneau en conflit pour l'hôte est refusé et rapporté.
* **Cahier de textes (25)** : 34 travaux, échéances décalées d'un nombre constant de jours (première au jour du chargement) ; titre vide → « Travail de la séance ».
* **Menus (63)** : 11 jours publiés, allergènes dans les notes.
* **Prêts CDI (60, 61)** : après `charger_cdi` ; ouvrage → exemplaire par titre et rang ; 56 prêts ouverts au comptoir (carte émise à une fiche emprunteur), dont 25 rendus aussitôt (historique) ; 4 refusés (exemplaire déjà prêté dans le jeu). Dates du comptoir = jour du chargement ; les retards du jeu ne sont pas reproduits.
* **Voyage (62, 62b)** : circuit complet de l'autorisation (création par un professeur d'anglais, 5 encadrants, 36 élèves, soumission, validation pédagogique, passage aux finances, budget validé par la comptabilité, autorisation par la direction) : le voyage est « ouvert ». Pas de car (pas de devis à signer). **Versements** (acompte 30 %, payé 100 %) : exigent les comptes de facturation des foyers ; tant que la facturation des familles n'est pas chargée, la comptabilité n'a aucune part à pointer (refus rapporté) ; rejouer `seed_demo` après la facturation les pose. L'autorisation parentale signée n'est pas chargée (document remis par la famille).
## Paliers 13 et 14 : calendrier et séances passées (2026-12-19)

**Constat corrigé.** Le palier 10 disait publier l'EDT « à partir du début de l'année » : en réalité le moteur d'EDT ramène la prise d'effet au jour du chargement (le forçage motivé n'autorise que « aujourd'hui », jamais le passé), et la version « reprise » qu'il ouvre pour le passé est vide, faute de créneaux historiques. Le jeu n'avait donc aucune séance avant le jour du chargement, et aucun jour de vacances : des séances (donc des appels) tombaient pendant les congés.

* `charger_calendrier` (palier 13, à lancer avant le palier 14) : les suites de jours fermés du fichier `02b_calendrier` deviennent des périodes `vacances` (trois jours de semaine ou plus) ou `ferie`, par `ref_creer_vacances` (le référentiel que lit le moteur de séances ; le week-end est déjà fermé par la grille). Libellés préfixés « (démo) ». Sur le jeu : 5 périodes (Toussaint, 11 novembre, Noël, février, printemps). Rejouable.
* `charger_seances_passees` (palier 14, après `charger_edt` et `charger_calendrier`) : sans toucher au moteur d'EDT, passe la version « reprise » vide à l'état « remplacée », fait valoir la version publiée dès la rentrée (deux mises à jour ciblées dans la base du jeu, après la garde « local ou labo », d'où une connexion propre à l'URL du chargeur), puis appelle la génération normale `ref_generer_seances` de la rentrée à la veille du jour du chargement, et régénère la suite de l'année (les séances posées pendant les vacances sont retirées). Sur le jeu au 2026-12-19 : 9 652 séances passées, rattachées à leur placement, aucune pendant les vacances ; 4 248 séances futures de vacances retirées. Second passage : rien.
* L'assiduité (appels, absences, retards) et le cahier de textes du jeu peuvent s'appuyer sur `ent_edt_seance` dès la rentrée. Les séances passées vont jusqu'à la **veille du jour du chargement** : un jeu régénéré pour une autre date (`--jour`) se charge de la même façon.
* Limite connue : les absences datées d'un jour de vacances du calendrier réel (le générateur du jeu n'en pose pas : il suit son propre calendrier, repris par le palier 13) restent à vérifier par le palier d'assiduité.
## Palier 17 : variables de paie, absences sans solde, décembre en préparation (2026-12-19)

`charger_paie_mois`, appelé en fin de `charger_paie_bulletins`, remplace le calcul « sans variable » des trois mois clos par le **flux réel** :
* **Engagements** : le compte du personnel crée un engagement « employeur inconnu / à préciser » daté du jour du chargement. Les 24 salariés de l'OGEC reçoivent un engagement `organisme_gestion` (nature du fichier 07, quotité du fichier 50) **daté de la rentrée** ; l'ancien est annulé (`corriger_engagement`), jamais supprimé. Sans cela, une absence d'octobre ou de novembre ne rencontre aucun engagement et suit le circuit de l'État (aucun élément de paie).
* **Absences sans solde** (générateur) : Joël Fabien 2 j le 12 et 13 octobre, Mélanie Couturier 3 j du 3 au 5 novembre, Karim Ouedraogo 8 j du 16 au 25 novembre. Nature `convenance` (liée au traitement « non rémunérée », règle `jours_ouvres`, maintien `aucun`), déclarées par la direction, **confirmées par l'agent** (une absence déclarée par un tiers reste « signalée »), validées par la direction.
* Pour septembre, octobre et novembre : éléments de paie préparés, période ouverte, variables importées et validées, période arrêtée par la direction, paie calculée par la gestionnaire, validée par la direction, journal transmis en brouillard. Les bulletins d'octobre (Joël) et de novembre (Mélanie, Karim) portent la retenue (brut de Karim en novembre : 2 850,00 € → 1 764,27 €, retenue au jour ouvré du calendrier de l'établissement, non au 21,67 du générateur : les bulletins du fichier 51 ne sont pas une référence).
* **Décembre** : période ouverte, trois primes (gestionnaire 150 €, Karim Ouedraogo 80 €, Nadia Berthier 80 €) **décidées par la direction** puis posées **en brouillon** par la gestionnaire (« primes à valider »). La prime de 400 € de la cheffe d'établissement n'est **pas** chargée : on ne décide pas de sa propre rémunération. La période reste ouverte.
* Rejouable : une période déjà ouverte n'est pas reprise (6 variables, 3 absences, rien de plus au second passage) ; le calcul d'un mois déjà fait est refusé et signalé dans les refus, comme avant.
* **Constat** : la fiche d'agent et l'engagement des 59 autres comptes du personnel restent « à préciser » (hors paie).
Vérifié sur PostgreSQL 16 local (jeu du 2026-12-11) : 72 bulletins validés, 3 éléments de paie (2, 3 et 8 jours), 6 variables.
**Non branché en base** (fichiers prêts, contrôlés hors ligne seulement) : examens, CPGE, conseils de classe, IA, notes de frais, régies et premier degré. Raisons : tables absentes de `ENT` (notes de frais, régies, premier degré, journal IA) ou services à brancher avec leurs droits propres (examens, CPGE, conseils). Le chargement en base de `charger_bourses` et `charger_cdi` n'a **pas** été exécuté contre une vraie base dans cette livraison (pas de PostgreSQL local) : à lancer sur un labo (`SCOLA_ENV=lab`) avant de s'y fier.
* **Voyage (62, 62b)** : circuit complet de l'autorisation, car compris : création par un professeur d'anglais, 5 encadrants, 36 élèves, soumission, validation pédagogique, prestataire de l'annuaire (créé par le secrétariat), devis du car (fictif, 6 000 €) choisi puis signé par la direction, budget validé par la comptabilité (devis + ligne « séjour » pour le reste du prix du fichier), autorisation par la direction : le voyage est « ouvert ». **Autorisations parentales** : campagne ouverte puis coupon papier au guichet pour les 23 participants dont l'autorisation est signée dans le fichier ; le voyage étant à l'étranger, tous les titulaires de l'autorité parentale signent (règle du service). **Versements** (acompte 30 %, payé 100 %) : exigent les comptes de facturation des foyers, donc l'appel de `charger_voyages` est le **dernier** de `seed_demo` (la facturation doit être chargée avant) ; sans eux, refus rapporté, et un rejeu les pose. Pas de scan de coupon.
