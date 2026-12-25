# Socle 21 — lot V16 « enseignements externes et contrôle du baccalauréat » : livraison

Date : 2026-11-28. Branche `claude/project-thread-5orqej`, base `origin/ENT` 06333a59. Conception : `docs/socles/21_EVALUATIONS.md` §17.15 (EVA-240 à 242, EVA-280), §23.3 (lot V16), règles R-V38, R-V45, R-29, R-V36, cas CE-67, CE-68, CE-91.

**Niveau : implémenté et testé en local (PostgreSQL 16, feature `labo`). La CI est à lire sur la PR. Ce lot n'est pas validé par Florian et n'est pas prêt pour le pilote.**

## 1. Ce qui est livré (faits)

V5 déclarait déjà un enseignement suivi hors de l'établissement (EVA-240) et saisissait sa moyenne de période (EVA-241). V16 ajoute ce qui manquait pour qu'une moyenne externe arrive à temps et pour que la fin d'année du lycée soit contrôlée.

### Migration 709 `eva_v16_externes_bac`

Additive et rejouable, en fin de tableau de `migrate.rs` (règle 38). Aucune migration versée n'est modifiée ; `MIGRATION_TAG` est inchangé (3808).

- **`eva_relance_externe`** : trace d'une relance de l'organisme (CNED, autre lycée, conservatoire…). Elle garde l'enseignement, la période, la classe de rattachement, le jour du geste, l'échéance (date d'arrêt visée), le canal (`courriel`, `telephone`, `courrier`, `autre`), le message réellement envoyé, l'auteur. Ajout seul ; **une relance par enseignement, période et jour**.
- **`eva_enseignement_externe_journal`** : journal en ajout seul des évolutions d'un enseignement externe que la garde de 477 permettait déjà sans trace (clôture `au`, libellé de l'organisme, référent) : valeurs avant et après, motif (3 à 500 caractères), auteur.
- **`eva_v16_eleves_classe_periode`** : élèves d'une classe pour une période (dernière affectation de classe qui recoupe la période).
- RLS posée sur les 2 tables (`tests_rls.rs` : +2) ; 2 entrées au registre des données, toutes deux internes (`perso`, non exportées).

### Service (`ent-db/src/evaluations_v16.rs`) et routes (`ent-api/src/evaluations_v16.rs`, 7 couples méthode et chemin)

| Route | Ce qu'elle fait | Qui |
|---|---|---|
| `GET /eva/v16/externes-attendus?periode_id&classe_id` | Moyennes externes attendues d'une classe pour une période : pour chaque enseignement suivi ailleurs par un élève de la classe, l'état (`saisie`, `en_attente`, `manquante`), la publication, la dernière relance, **à relancer** (J-15) et **en retard** (après l'arrêt). Totaux. | direction, secrétariat |
| `GET /eva/v16/enseignements-externes/{id}/relance-preparee?periode_id` | Message préparé : objet, destinataire (référent), texte avec l'état civil, la classe, la matière, l'organisme et la date d'arrêt. | direction, secrétariat |
| `POST /eva/v16/enseignements-externes/{id}/relances` | Trace la relance faite par la personne (canal, message envoyé ou, à défaut, le message préparé). Refusée si la moyenne est déjà saisie ; une seule par jour. | direction, secrétariat |
| `GET /eva/v16/enseignements-externes/{id}/relances` | Relances tracées, la plus récente d'abord. | direction, secrétariat |
| `POST /eva/v16/enseignements-externes/{id}/modifier` | Clôture, réouverture, libellé, référent, avec motif ; compare-et-écrit ; un geste sans changement n'écrit rien. | direction |
| `GET /eva/v16/enseignements-externes/{id}/journal` | Journal des évolutions. | direction, secrétariat |
| `GET /eva/v16/controle-bac?periode_id&classe_id` | Contrôle du baccalauréat (EVA-280) : voir ci-dessous. | `periodes.verrouiller`, `notes.corriger`, professeur principal de la classe |

**Fenêtre de relance (EVA-242)** : une moyenne non saisie (ou « en attente ») devient à relancer à J-15 de la date d'arrêt effective de la classe (à défaut celle de la période), si aucune relance n'a été tracée depuis l'ouverture de cette fenêtre. Après l'arrêt (date passée ou classe arrêtée), elle est « en retard » et redevient à relancer sept jours après la dernière relance.

**Contrôle du baccalauréat (EVA-280, R-V45, CE-91)** : applicable aux classes de 1ʳᵉ et de terminale (voie générale et technologique), sur la dernière période de l'année de leur périodisation. Pour chaque élève de la classe, il liste les enseignements suivis sans moyenne annuelle chiffrée (une période au moins avec une moyenne, moteur de V1, moyennes externes comptées comprises) :
- hors dispense d'enseignement et inaptitude totale de l'année (port de V4) ; une dispense de tous les enseignements exclut l'élève ;
- hors dispositifs, accompagnement et « autre » de l'offre ; une option facultative est listée avec `facultatif = true` (information) ;
- un enseignement suivi ailleurs et compté (R-V38) est attendu comme les autres, avec `externe = true` ;
- l'état de la dernière convocation à l'**évaluation de remplacement** de l'année dans la matière (V4) est indiqué ; `sans_remplacement` compte les manques non facultatifs sans convocation (R-29 : à proposer).

Le contrôle **ne bloque rien** : le remède réglementaire est l'évaluation de remplacement. Le contrôle bloquant de la 3ᵉ est celui de V8 (PR 178).

## 2. Décisions prises par défaut (D-069, à relire par Florian)

1. **Droits, sans nouvelle `Action`** : moyennes attendues, relances et journal relèvent de `notes.corriger` (direction) et de `livrets.exporter` (secrétariat, portée établissement), parce qu'EVA-242 vise le secrétariat qui suit les dossiers externes. Le statut exact d'une moyenne (dont une dispense) n'est servi qu'à la direction ; le secrétariat voit seulement « saisie ». Faire évoluer un enseignement externe reste à la direction, qui l'a déclaré (V5). Le contrôle du baccalauréat suit les droits du pilotage de V8.
2. **ScolIA ne contacte jamais l'organisme** : rien ne passe automatiquement entre deux établissements (D-013, CE-68) et un envoi de message est soumis à une personne. Le lot prépare le message et trace le geste.
3. **État civil dans le message** (R-V36 : document pour un tiers), pas le prénom d'usage.
4. **Sans date d'arrêt fixée**, l'échéance d'une relance est la fin de la période, et la moyenne n'est jamais « à relancer » d'office.
5. **Relance après l'arrêt** : tous les sept jours tant que la moyenne manque.
6. **Niveaux du baccalauréat** reconnus par le code ou le libellé du niveau (`1re`, `1G`, `Première`, `Tle`, `Terminale`…) ; un code ou un libellé qui contient le **mot** « pro » ou « CAP » est exclu (le contrôle continu de R-29 vise le baccalauréat général et technologique ; « Terminale Prométhée » n'est pas exclue, contre-revue C5).
7. **Inaptitude totale** (EPS) traitée comme une dispense pour ce contrôle : aucune moyenne annuelle n'est attendue.
8. **Relances et journal non exportés** au titre de la portabilité : ce sont des faits internes d'organisation ; la moyenne obtenue est exportée par `eva_moyenne_externe` (V5).

## 3. Tests

- 3 scénarios en base (`ent-db/src/tests_evaluations_v16.rs`) :
  - moyennes attendues, fenêtre J-15, relance préparée (état civil, date, référent), traçage (canal fermé, une par jour, message préparé gardé), « en attente » (statut caché au secrétariat), moyenne saisie (plus de relance), retard après l'arrêt, droits (professeur, CPE, famille refusés ; enseignement inconnu sans oracle), période étrangère à la classe, ajout seul ;
  - évolutions d'un enseignement externe : secrétariat refusé, motif court, fin avant le début, clôture et référent journalisés, geste sans changement sans journal, réouverture et effacement du référent, lecture du journal, enseignement clos plus attendu ni relançable, ajout seul ;
  - contrôle du baccalauréat : non applicable sur T1, manques sur T2 (élève complet, dispense, enseignement du CNED compté, remplacement convoqué), moyenne externe saisie qui vaut moyenne annuelle, classe sans niveau, droits (secrétariat, professeur non principal, famille refusés ; professeur principal admis).
- 3 tests unitaires : niveaux du baccalauréat, fenêtre de relance, message préparé.
- Séparation : les 7 couples méthode et chemin sont refusés (403) aux parents (dont un autre foyer et un parent sans droits) et aux élèves (`separation.rs`).

## 4. Ce qui reste (non fait)

- Les écrans Leptos (tableau des moyennes attendues, contrôle du baccalauréat). Ce lot ne livre que l'API, comme V8 et V10.
- Une tâche dans l'« à-faire » unifié du socle 29 pour les moyennes à relancer, et un rappel du passage quotidien : la liste est calculée à la demande.
- CE-69 (appréciation seule d'un conservatoire, sans moyenne) : demande un nouveau statut de `eva_moyenne_externe` et la reprise des gardes de 478 ; à traiter avec la publication des moyennes externes.
- CE-88 (dossier de transfert) : relève du lot V15 (secrétariat).
- Isolation entre établissements par HTTP : couverte par la RLS des deux tables et par `TenantTx` ; pas de test A → B dédié.

## 5. Contre-revue (2026-11-28) et décisions

Contre-revue : `revues/21_V16_EXTERNES_BAC_CONTRE_REVUE.md` (dossier partagé du projet). Correctifs : commit `c9fbeaee6`.

| Constat | Sort |
|---|---|
| E1 — une dispense de quelques jours retirait la matière, ou l'élève entier, du contrôle | **Corrigé** (C1) : seule une dispense qui couvre l'année (première à dernière période), sur toutes les fiches de l'élève, retire la matière ; test `v16_controle_bac_dispense_courte_ne_retire_pas_la_matiere` |
| E2 — une seule période notée vaut « moyenne annuelle » | **Tranché par Florian le 2026-11-30 : oui.** Le comportement est retenu tel quel (voir ci-dessous) |
| M1 — le contrôle porte sur tous les enseignements de l'année, y compris ceux évalués par épreuve terminale | **Décision à prendre**, laissé en l'état (voir ci-dessous) |
| M2 — la branche « cours de la classe » ignorait exclusions, cours fermés, élèves sortis | **Corrigé** (C2) : public du cours par `ent_public_cours_jour` seul (qui tient aussi la date de sortie) ; test `v16_controle_bac_cours_exclu_ou_ferme_non_compte` (élève exclu, cours fermé) ; élève sorti non testé |
| M3 — professeur principal reconnu sans état ni dates de service | **Corrigé** (C3) : service non annulé et en vigueur au jour ; test `v16_controle_bac_pp_service_annule_ou_echu_refuse` |
| F1, F3, F8 d | Corrigés (C4 bornes relues `FOR SHARE` dans la transaction de la relance ; C5 « pro » et « cap » comme mots ; C6 objet « Moyenne en … ») |
| F2, F4 à F7, F9 (reste) | Non traités (faibles) |

**E2, décision de Florian du 2026-11-30.** Question : « une seule période notée vaut-elle moyenne annuelle du
baccalauréat ? » Réponse : **oui**. Le contrôle garde la règle livrée : une matière a une moyenne annuelle dès qu'une
période de l'année en a une (moteur unique, moyennes externes comptées comprises) ; un élève noté au S1 seulement, ou
au T1 seulement, n'est pas listé. Le test du lot qui l'entérine (moyenne externe saisie au T1 seulement) reste la
référence. La décision est rappelée en commentaire à l'endroit du calcul (`evaluations_v16.rs`, `avec_moyenne`).

**M1, décision à prendre (sans réponse à ce jour).** Le contrôle porte sur tous les enseignements suivis de l'année hors
dispositif, accompagnement et « autre », donc aussi sur ceux évalués par épreuve terminale (philosophie, spécialités de
terminale, français de 1ʳᵉ) ou en cours de formation (EPS), et les compte dans `sans_remplacement`. Laissé en l'état,
parce que c'est le défaut le plus prudent sans liste réglementaire relue : le contrôle est en lecture seule et ne
bloque rien, et un enseignement listé à tort se voit, alors qu'un enseignement retiré à tort ferait manquer un élève.
À trancher avec la liste des enseignements à évaluation chiffrée annuelle (R-29, arrêté du 16/07/2018 modifié, art. 2,
à relire) : liste paramétrable par niveau, ou marque `releve_r29 = false` hors de cette liste.

## 6. Lien avec les PR ouvertes

Indépendant des lots V3f, V4b, V6, V7, V8, V10, V11 et V14 (PR 175 à 182) : aucune de leurs tables n'est touchée. Les seuls fichiers communs sont les registres (`migrate.rs`, `lib.rs`, `registre_donnees.rs`, `tests_rls.rs`, `routes_src.rs`, `MIGRATIONS.md`), en fin de liste.

## 7. Écrans web (fil 40, 2026-12-06)

Écrans Leptos sur les routes `/eva/v16/*` existantes (aucune route ni migration ajoutée), module
`ent-web-app/src/modules/evaluations_externes/` et client `ent-web-api/src/evaluations_v16.rs` :

- `/web/evaluations/externes` : moyennes externes attendues d'une classe et d'une période (état, « à relancer » dès J-15,
  « en retard », dernière relance), relance de l'organisme (message préparé à relire, **rien n'est envoyé par ScolIA**,
  canal puis trace de la relance), historique des relances, et pour la direction : clôture, organisme, référent, journal.
- `/web/evaluations/controle-bac` : contrôle des moyennes annuelles de première et de terminale, regroupé par élève,
  avec l'évaluation de remplacement convoquée ou « à proposer » (R-29). Une lecture : rien n'est bloqué. Les noms viennent
  de la classe ; un élève absent de la liste est dit « Élève non listé », jamais par son identifiant.

Modèle d'écran testé en natif (8 tests : bornes du message et du motif, liste fermée des canaux, regroupement, phrases).
Clippy SSR et wasm32 `-D warnings` et `cargo test` verts en local. **Niveau : implémenté ; non parcouru dans un
navigateur (clavier, 375 px, axe-core), non testé contre le backend en local (pas de PostgreSQL ici) : CI de la PR.**
Le serveur reste juge des droits (403 affiché par `ErreurChargement`) ; les entrées de menu suivent `periodes.verrouiller`
(contrôle du bac, modification) et `livrets.exporter` (moyennes attendues).
