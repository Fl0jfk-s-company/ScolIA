# Socle 21 — lot V15 « secrétariat des bulletins » : livraison

**Date :** 2026-11-28 — **Branche :** `claude/project-thread-ejwtcg` (depuis `origin/ENT` 06333a59) — **PR en brouillon vers `ENT`**.
**Niveau :** *implémenté + testé en local* (PostgreSQL 16 local, base neuve, `--locked`, `ENT_ENV=test`) ; **CI GitHub : voir la PR** ;
**non validé par Florian ; non prêt pilote.** Migrations **717** et **718** (plage d'extension 701–719 du socle 21, attribuées
à ce lot par le coordinateur).

Conception : `21_EVALUATIONS.md`, §17.15 (EVA-244 à EVA-255), §18 (R-V31 à R-V47), §14.6 (pièges de droits), §23.3 (V15).
Faits, hypothèses et décisions sont séparés ; les décisions prises sans question (D-069) sont au §4, chacune avec sa valeur
prudente.

## 1. Ce qui est fait

| Action | Réalisation | Règles | Tests |
|---|---|---|---|
| **R-V47** destinataires calculés à la publication | `figer_destinataires`, appelé **dans la transaction** de `publier_bulletins_for_actor` (S2-7) : une ligne par personne retenue et par version publiée (`eva_v15_destinataire`, ajout seul), canal `ent` (compte parent) ou `papier` (sans compte, adresse lisible) | R-V47, R-V43 (valeur prudente, §4.1), CE-73 | destinataires de Hannah et Michael ; M. Corner (interdit) et parent_tom (sans le droit) absents |
| **Lecture famille resserrée** | `eva_acces_bulletins` : un responsable **sous restriction** (interdiction de communication, ordonnance de protection quel que soit l'objet, gel, lien suspendu ou hors dates) ne lit **plus aucun** bulletin, même si son lien ouvre encore les notes ; un ancien élève lit les siens **un an** après son départ | §14.6-2, §14.6-5, §14.6-12, Q-EV22 | liste, détail et PDF refusés à parent_lea dès l'interdiction ; le personnel lit toujours ; délai d'un an (test unitaire, années bissextiles) |
| **EVA-246** contrôle avant publication | `eva_v15_controler_for_actor` : bloquants (bulletin absent, sans moyenne, aucun destinataire, destinataire sans canal, **restriction qui ne vise aucune personne identifiée**) et avertissements (appréciation vide, texte trop long > 600 caractères, **prénom d'un autre élève** de la classe, mot entier) ; jamais le texte d'une appréciation ni un motif de protection | EVA-246, R-N51 | 3 scénarios ; aucun libellé ne contient le fondement ni la consigne |
| **EVA-247** publication programmée | `eva_v15_programmer_for_actor` (direction) : contrôle **sans bloquant** et **postérieur à la dernière génération** ; heure à venir ; une seule active par classe et période ; `remise_main_propre_le` noté. Publieur `eva_v15_executer_programmations` branché sur la boucle de 5 minutes d'`ent-api` (`eva_v15_publications_programmees_tous`) : relit le droit de l'auteur, l'état de la période et la fraîcheur du contrôle (échec codé `droit_retire`, `periode_rouverte`, `controle_perime`) | EVA-247, R-V47, CE-78 | rien avant l'heure ; 3 publiés après ; période rouverte → échec et rien de publié ; annulation motivée ; date de mise en ligne figée en base |
| **EVA-248** lot d'impression | `eva_v15_produire_lot_for_actor` (`initial`) : destinataires papier figés, **relus à l'instant** (R-V39 : écartés comptés, jamais nommés) ; une enveloppe par personne, ou par **foyer** à la même adresse ; **jamais deux foyers dans une enveloppe** même à la même adresse écrite ; fratrie d'un même destinataire regroupée ; tri par adresse ; nombre d'envois, de bulletins et de pages ; bordereau PDF stocké | R-27, R-V39, S-131 (non lu) | mère : Susan + Michael dans une enveloppe ; père (autre foyer, même adresse) : la sienne ; interdiction posée après publication → père écarté au lot suivant |
| **EVA-249** renvoi de la seule v2 | nature `rectificatif` : bulletins publiés en version ≥ 2, aux destinataires papier des versions antérieures, relus à l'instant ; mention « Bulletin rectifié » au bordereau | EVA-249 | un envoi (Susan v2 à la mère), le père interdit entre-temps écarté |
| **EVA-251** duplicata | `eva_v15_duplicata_for_actor` : version **publiée** seulement ; demandeur responsable relu à l'instant (lien, restriction, droit) → refus **neutre** sinon ; mention « Duplicata délivré le … » (jour de l'établissement) ; journal | R-V39, R-V33 | mère : oui ; père interdit, M. Corner (sans lien avec Susan), personne sans adresse : refus neutre, aucun duplicata journalisé ; version remplacée : refus |
| **EVA-244** guichet | `eva_v15_guichet_for_actor` : chaque personne liée, `peut_recevoir`, et un **bandeau unique** (« ne rien remettre ni communiquer ; voir la direction »), sans fondement ni motif | EVA-244, R-N51 | M. Corner : bandeau ; mère : peut recevoir ; professeur : 403 |
| **EVA-252** archives | `eva_v15_rechercher_archives_for_actor` : nom, prénom (usage ou état civil), naissance, INE, année ; élèves partis compris ; versions publiées seulement ; **journal des NOMS des critères**, jamais leurs valeurs ; 50 résultats au plus | R-V26, minimisation | journal sans la valeur cherchée ; professeur : 403 ; aucun critère : refus |
| **EVA-254** registre annuel | `eva_v15_constituer_registre_for_actor` : bulletins publiés de l'année pour la classe, chaque pièce référencée par son **empreinte** (bulletin immuable, 182), index PDF, version incrémentée à chaque reconstitution, DUA 50 ans par défaut, 10 sur choix | R-35 | 3 pièces (v2 de Susan, pas sa v1) ; v2 du registre en DUA 10 ; DUA 20 refusée |
| **EVA-255** dossier de transfert | `eva_v15_dossier_transfert_for_actor` : départ enregistré exigé ; refusé tant qu'une note datée d'avant le départ n'est pas publiée ; **état civil** (nom de naissance, prénoms d'état civil) ; moyennes et appréciations des bulletins publiés ; aucune rubrique « accompagnements » | R-V42, R-V36, R-V37 | sans départ : refus ; note non publiée : refus ; puis dossier produit et relu à l'identique |
| **Routes** `/eva/v15/*` | 11 routes (`ent-api/src/evaluations_v15.rs`), personnel du secrétariat seulement | — | `separation.rs` : 403 à la famille, à l'élève, au professeur, à la CPE, à la comptabilité, à l'infirmerie, au psychologue sur les 11 routes |

**Base (717, 718)** : 11 tables, toutes avec RLS forcée (`ent_rls_poser`), clés étrangères composées par établissement,
aucune colonne JSON (D-036), aucune adresse ni motif copiés. Journaux en **ajout seul** (UPDATE, DELETE, TRUNCATE refusés) ;
programmation : seules les transitions `programmee → executee | annulee | echouee`, champs figés. Fonctions avec
`search_path` fixé. Registre des données : 11 entrées (`evaluations_pedagogie`, hors de l'extrait : journaux internes ;
les bulletins eux-mêmes restent dans l'extrait via `ent_bulletin`). Compte RLS de `tests_rls.rs` : **+11**.

## 2. Ce qui n'est pas fait

* **Interface** : aucun écran (ni Leptos, ni `ui.rs`, F-001). Les routes sont prêtes pour l'écran du secrétariat.
* **PDF/A** du registre : le registre est un index PDF qui référence les bulletins publiés par empreinte ; la conversion
  PDF/A et l'assemblage en un seul fichier ne sont pas faits **[NV]**.
* **Lot d'impression** : le bordereau liste les envois ; l'impression de chaque bulletin nominatif se fait depuis son PDF.
  Aucune fusion de PDF.
* **EVA-250** relevés de notes en lot : non fait (dépend du relevé du lot V7, PR 177, non versé).
* **Versement des PV de conseils** au registre (EVA-254, seconde moitié) : non fait (socle 23).
* **R-V34** `recevoir_bulletins` : le droit n'existe pas encore sur le lien (§4.1).
* **Prénom d'usage** (EVA-245) : les documents internes portaient déjà le prénom d'usage (`ent_eleve.prenom`, projection
  de 280) ; le dossier de transfert porte l'état civil. Aucun autre export modifié.

## 3. Faits vérifiés en local

* `cargo test -p ent-db --features labo --lib -- evaluations_v15 tests_evaluations::` : **12 passés** (3 scénarios V15
  sur base, unitaires V15, et les scénarios existants du bulletin, pour vérifier que la lecture resserrée, le gel des
  destinataires et le filtre de notification ne cassent rien).
* `registre_donnees`, `tests_rls::` : 27 passés. `ent-api --test separation` : 64 passés (dont le test V15).
* `cargo clippy --workspace --all-targets` et `--features ent-api/labo,ent-lab/labo`, `-D warnings` : voir la PR.

## 4. Décisions prises par défaut (D-069)

1. **Destinataire d'un bulletin** : lien actif, fiche non absorbée, `peut_voir_notes` (tant que `recevoir_bulletins` n'existe
   pas : un parent sans exercice de l'autorité qui voit les notes reçoit le bulletin, celui qui ne les voit pas ne le reçoit
   pas ; la valeur prudente est de ne rien élargir). Exclu : interdiction de communication, **toute** ordonnance de
   protection (quel que soit l'objet : l'établissement est caché, CE-73), gel du sujet.
2. **Restriction sans personne identifiée** (libellé seul) : **bloquant** du contrôle et refus de tout duplicata au
   responsable de l'élève (on ne sait pas qui elle vise).
3. **Canal papier** : personne sans compte avec une adresse lisible. Une adresse protégée n'est jamais dans
   `ent_personne.adresse` : la personne est alors « sans canal » (bloquant), à traiter par la direction.
4. **Enveloppe** : une par personne, ou une pour les responsables d'un **même foyer** à la même adresse ; deux foyers
   différents ne partagent jamais une enveloppe, même si l'adresse écrite est identique.
5. **Droits** : le secrétariat agit avec `bulletins.publier` **ou** `livrets.exporter` (le secrétariat a le second par
   défaut) ; la programmation exige `bulletins.publier`. Un droit fin `bulletins.secretariat` reste à créer (pas d'action
   nouvelle dans ce lot pour ne pas toucher `Action::TOUTES`, que plusieurs PR ouvertes modifient).
6. **Ancien élève** : lecture jusqu'au même jour de l'année suivante inclus (28 février si le départ est un 29 février).
7. **Duplicata** : seule la version publiée ; demandeur `responsable` (personne liée, relue à l'instant) ou `eleve`.
8. **Dossier de transfert** : refusé tant qu'une évaluation **ouverte** de l'élève, datée d'avant son départ et portant une
   note, n'est pas publiée.

## 5. Questions pour la suite (sans blocage)

* Q1 : créer `bulletins.secretariat` et `recevoir_bulletins` (socle 4). La notification `note.bulletin_publie`
  (consommateur `d6.evaluations`) **relit à l'instant** les destinataires (`calculer_destinataires`, canal `ent`) : un
  parent sous restriction n'est plus notifié, même si son lien ouvre les notes.
* Q2 : S-131 (réglage du lot d'impression) non lu.

## 6. Correctifs de la contre-revue (C1 à C8, sans migration)

Contre-revue : `revues/21_V15_SECRETARIAT_BULLETINS_CONTRE_REVUE.md` (dossier partagé du projet).

* **C1 (E1)** : le dossier documentaire (`actor_can_read_document`) applique la même règle que `/bulletins/*` au bulletin
  déposé au tiroir famille : le responsable sous restriction et l'ancien élève hors délai ne le lisent pas, et il
  n'est **pas listé** (pas même verrouillé) pour eux.
* **C2 (E2a-b)** : élève en confidentialité renforcée absent pour le secrétariat (tiers) : retiré des archives avant
  le journal ; guichet, duplicata et dossier de transfert → introuvable. La direction le voit.
* **C3 (E3a)** : une interdiction posée par libellé vise les liens créés après elle et non confirmés (D25, même
  prédicat que `ent_eleve_lien_communicant`) : ni destinataire, ni lecteur.
* **C4 (E4)** : `eva_v15_controle_ligne`, `eva_v15_destinataire`, `eva_v15_duplicata`, `eva_v15_transfert` déclarées
  `Reste` dans `TABLES_ELEVE`.
* **C5 (M1-1)** : la programmation exige le **dernier** contrôle de la classe et de la période.
* **C6 (M2)** : « ne pas solliciter » ne prive pas du bulletin (destinataire papier ou ENT).
* **C7 (M3)** : le dossier de transfert ne porte que les bulletins de l'année scolaire du départ.
* **C8 (M4)** : le lot exige aussi `responsables.adresses.lire`, le guichet `responsables.lire`.

### 6.1 Vérification des correctifs (2026-11-30) : élevés et moyens restants

* **E2c (défaut prudent, D-069)** : pour un tiers (secrétariat sans le groupe « sensible »), un élève en confidentialité
  renforcée est **compté sans être nommé** au contrôle (ligne sans identifiant, « Élève à confidentialité renforcée :
  voir la direction ») et **n'est pas imprimé** dans son lot (`nb_eleves_proteges`) ; son envoi papier relève de la
  direction, qui le voit et l'imprime. Test : fin de `rectificatif_archives_registre_et_transfert`.
* **E3b (défaut prudent, D-069)** : la publication directe (`publier_bulletins_for_actor`) est **refusée pour toute la
  classe** tant qu'un élève a une restriction en vigueur qui ne vise aucune personne identifiée (bloquant
  `restriction_non_rattachee` du contrôle), comme la programmation. Relu dans la transaction de publication. Les autres
  bloquants (« sans canal », « aucun destinataire ») ne bloquent toujours que la programmation : à décider.
  Test : fin de `programmation_relue_a_l_heure_et_bloquants`.
* **M1 (2) et (4)** : à l'heure, ce bloquant relu clôt la programmation en `controle_bloquant` ; toute autre erreur de
  publication clôt en `publication_impossible` (code ajouté au `CHECK` de 717, non versée) **sans arrêter** les
  programmations suivantes. **M1 (3)** : la programmation est verrouillée (`FOR UPDATE SKIP LOCKED`) pendant la
  publication et close dans la même transaction (nombre de lignes lu) ; une annulation concurrente attend puis répond
  « déjà exécutée ». Test de (2) : `programmation_relue_a_l_heure_et_bloquants` ; (3) sans test de concurrence.

Restent ouverts : R-V43 (parent sans exercice de l'autorité sans « voir les notes » : décision de Florian), F1 à F7.

## 7. Écrans web (fil 35, 2026-12-06)

Écrans Leptos du secrétariat, sur les routes `/eva/v15/*` existantes (aucune route ni migration ajoutée) :
`/web/evaluations/secretariat` (contrôle avant publication, publication programmée et annulation motivée, lot d'impression
avec bordereau PDF, registre annuel) et `/web/evaluations/guichet-bulletins` (recherche dans les archives, « qui peut
recevoir un document », duplicata demandé après lecture du guichet, dossier de transfert). Modèle d'écran testé en natif
(11 tests) ; test de rendu dans `ent-web-server/tests/evaluations_v10.rs` (pas de nouveau binaire de test : l'archive nextest sature le disque du runner) ; clippy SSR et wasm32 `-D warnings` verts en local.
**Niveau : implémenté ; test de rendu contre le serveur non lancé en local (mémoire), CI de la PR.** Aucun motif de
protection n'est affiché (R-N51) ; le serveur reste juge des droits (403 affiché par `ErreurChargement`).
