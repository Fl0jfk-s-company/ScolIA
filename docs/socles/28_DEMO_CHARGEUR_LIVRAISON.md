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
## Palier 13 : modules récents (bourses, CDI) et contrôles hors ligne (2026-12-19)

Le générateur (hors dépôt, dossier `demo/generateur` du projet) produit désormais, après les fichiers 01 à 74 (inchangés à graine égale), les fichiers des modules récents : examens (80 à 82), CPGE (75 à 75g), bourses (85 à 85d), conseils de classe (18b à 18e), CDI comptoir (61b à 61f), IA (90 à 90d), notes de frais (91 à 91c), régies (92 à 92c) et premier degré (95 à 95h). `verifier_demo.py` passe de 31 à 94 contrôles (3 jours de référence testés).

Dans le chargeur (`crates/ent-demo/src/charger_modules.rs`) :

- `controler_modules` (appelé par `controler`, donc par `seed_demo --verifier` et `--charger`) : clés étrangères vers les élèves, cohérence des dossiers de bourse (échelon, montant et mode si et seulement si accordée ; motif d'un refus), épreuves ↔ sessions, exemplaires ↔ notices et ouvrages, premier degré ↔ classes et foyers, régisseur ≠ suppléant. Un fichier absent est ignoré.
- `charger_bourses` : rôle « Bourses (démo) », campagne de l'année, 43 dossiers avec leurs gestes (instruction, accord, refus, annulation) par les services du lot B0. Rejouable.
- `charger_cdi` : rôle « CDI (démo) », une localisation par genre, 20 notices, 120 exemplaires (autant que d'ouvrages portant le titre). Prêts, cartes et réservations ne sont pas chargés ici (ils passent par le comptoir). Rejouable.

**Non branché en base** (fichiers prêts, contrôlés hors ligne seulement) : examens, CPGE, conseils de classe, IA, notes de frais, régies et premier degré. Raisons : tables absentes de `ENT` (notes de frais, régies, premier degré, journal IA) ou services à brancher avec leurs droits propres (examens, CPGE, conseils). Le chargement en base de `charger_bourses` et `charger_cdi` n'a **pas** été exécuté contre une vraie base dans cette livraison (pas de PostgreSQL local) : à lancer sur un labo (`SCOLA_ENV=lab`) avant de s'y fier.
