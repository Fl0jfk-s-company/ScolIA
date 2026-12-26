# Six fonctions demandées et manquantes — conception

Date : 2026-12-26. Statut : **conçu, rien n'est codé**. Base lue : `claude/project-thread-9u4x2k` (paquet 11), `origin/main` en lecture seule, carnet d'idées de `ent-mc0hoe`.

**[F]** fait vérifié dans le dépôt ; **[R]** recommandation ; **[NV]** règle à faire vérifier avant mise en service. Les valeurs par défaut suivent D-069 (prudentes, réglables). La liste « à cocher face à Charlemagne » est un document à part.

| # | Fonction | Migration | Lot |
|---|---|---|---|
| 1 | Masques des boîtes à téléphones | aucune | A |
| 2 | Anniversaires | 7000 | A |
| 3 | Échéances du bâtiment (I-026) | 7001 | B |
| 4 | Copilote du calendrier annuel (I-029) | 7002 | B |
| 5 | Traduction des messages (I-015) | 7005 | C |
| 6 | Simulateur d'effectifs et de moyens (I-024) | 7010 | A |

**Numéros à réserver : 7000 à 7019** [R] (7003, 7004, 7006 à 7009, 7011 à 7019 en marge). Aucun fichier `7xxx` à quatre chiffres dans les branches distantes locales, ni dans `NUMEROS_MIGRATION.md` [F]. Le coordinateur inscrit la plage avant le lancement.

---

## 0. Règles communes aux six fonctions

**Chemins.** Racine Rust : `ent-rust/`. « ent-db », « ent-api », « ent-types » désignent `crates/<nom>/src/` ; « web-api » et « web-app » désignent `web/crates/ent-web-api/src/` et `web/crates/ent-web-app/src/`.

**Modèle de code à copier** : l'annuaire « Qui appeler ? » (`ent-db/annuaire_telephones.rs`, `ent-api/annuaire_telephones.rs`, `ent-types/annuaire_tel.rs`, `web-api/annuaire_tel.rs`, `web-app/modules/qui_appeler/`, migration 6912). C'est le module complet le plus court.

**À faire pour chaque lot**
- Requêtes dans `TenantTx::begin(pool, etab)` avec `etablissement_id = $1` ; droit vérifié dans ent-db par `a_action_etablissement` ; objet d'un autre établissement = 404.
- Tables : `etablissement_id` non nul et non nil, clés étrangères composites, `ent_rls_poser(ARRAY[…])`, aucune colonne JSON (D-036), fonctions SQL à `search_path` fixé. Migration additive et rejouable.
- Déposer le `.sql` dans `migrations/`, sans toucher `migrate.rs` ni `migrations_versees.txt`. Note du lot : `docs/socles/migrations/<premier numéro>.md`.
- Déclarer chaque table dans `ent-db/registre_donnees.rs` (le test RLS compare ce registre à la base) ; `.perso().export()` si elle concerne une personne.
- Nouveau droit : l'ajouter **en fin** de catalogue dans `crates/ent-auth/src/actions.rs` (énumération, `TOUTES`, code, libellé, portées admises, bloc `modele_par_defaut` isolé), car des tests repèrent les droits par position.
- Écran web : route dans `web-app/lib.rs`, constante et entrée de menu dans `noyau/navigation.rs`, droit dans `noyau/droits_moteur.rs`. Lire `docs/FRONTEND_LEPTOS.md` avant.
- Mobile : `contrat/mobile/routes.txt`, fixture produite par `ent-api/tests_contrat_mobile.rs`, cœurs Kotlin et Swift ensemble.

**Réglages simples** (nombre, oui/non, heure) : registre de `ent-db/structure_etab.rs` (`fn registre()`), stocké dans `ent_parametre`, servi par `/structure/parametres`. Aucune table pour cela.

**Travaux de fond** : `ent-api/taches.rs` + catalogue `ent-db/auto_taches.rs` ; si l'établissement peut couper l'automatisme, l'ajouter à `ent-db/automatismes.rs` **et** consulter `automatisme_actif` là où il agit, avec un test.

---

## 1. Masques nominatifs des boîtes à téléphones

### 1.1 Existant
- main [F] : un fichier Excel est déposé, le PDF est fait dans le navigateur, 2 feuilles A4 par classe.
- ENT [F] : page `web-app/modules/imprimes/` (trombinoscope, cartes, fiches) ; routes `ent-api/courriers_imprimes.rs` ; service `ent-db/courriers_imprimes.rs` ; élèves par `list_trombi_classe_for_actor` ; moteur `crates/ent-pdf` (polices incorporées, `trait_libre` avec pointillés).
- **Aucun fichier à déposer dans l'ENT** : les classes viennent de la base.

### 1.2 Géométrie reprise de main (cm, impression à 100 %)
Bloc 36 × 26, 4 colonnes × 12 rangées = 48 encoches ; encoche 8 × 1 ; écarts 0,8 (horizontal) et 1 (vertical) ; ouverture à découper 8,2 × 1,3, centrée sur l'encoche. Chaque feuille porte la moitié du bloc (18 × 26), centrée sur la page A4.

- Marge haute = (26 − 12 × 1 − 11 × 1) / 2 = 1,5 ; marge de côté = (36 − 4 × 8 − 3 × 0,8) / 2 = 0,8.
- Rang r (0 à 47) : colonne = r / 12, rangée = r mod 12 ; feuille gauche si colonne < 2. Remplissage **de haut en bas, puis colonne suivante**.
- Nom au-dessus de l'encoche : « NOM Prénom » gras, de 11 à 6 pt, 5,8 cm au plus ; sinon deux lignes à 6 pt ; en dernier recours coupé par « … » et **signalé**. Une flèche vers le bas de chaque côté.
- Encoche attribuée : rectangle pointillé noir (à évider). Encoche libre : trait gris continu (reste fermée).
- En tête : « Classe X — Feuille 1/2 (gauche) », répété dans la zone découpée. En pied : trait témoin de 10 cm et « Imprimer à 100 % (taille réelle) ». Préférence PDF `PrintScaling None`.

### 1.3 À coder
- `crates/ent-pdf/src/masque.rs` : fonctions pures `position(rang, modele)`, `ajuster(nom, prenom)`, `rendre_masques(meta, modele, classes) -> (octets, retouches)`. Unité interne : millimètre converti en points. Ajouter `PrintScaling None` au catalogue PDF **pour ce document seulement**.
- `ent-db/courriers_imprimes.rs` : `masques_telephones_for_actor(etab, acteur, role, classes)`.
- Réglages (`structure_etab.rs`, socle 7, entiers en mm) : `masques.colonnes` (4), `masques.rangees` (12), `masques.encoche_largeur` (80), `masques.encoche_hauteur` (10), `masques.ecart_horizontal` (8), `masques.ecart_vertical` (10), `masques.bloc_largeur` (360), `masques.bloc_hauteur` (260). Un modèle impossible (colonnes impaires, demi-bloc plus grand qu'une A4, encoches hors du bloc) est refusé à la génération avec une phrase claire.

| Route | Effet |
|---|---|
| `GET /courriers/imprimes/masques/apercu?classes=3A,3B` | par classe : effectif, encoches vides, élèves sans encoche, noms retouchés, nombre d'élèves non nommés |
| `GET /courriers/imprimes/masques?classes=3A,3B` | PDF, `Cache-Control: no-store` |

`classes` vide = toutes les classes visibles, 80 au plus.

### 1.4 Droits et données
- Mêmes droits que le trombinoscope ; de plus, `eleves_suivis_restreints` doit rendre `None` : un professeur limité à un groupe produirait un masque incomplet, il reçoit un refus expliqué.
- Un élève protégé n'est **pas nommé** (le masque est posé dans la classe) : son encoche reste ouverte avec « Réservé ». L'aperçu donne seulement le nombre.
- Impression tracée une fois par classe (`tracer_consultation`). Aucun fichier conservé.

### 1.5 Écran
Quatrième document de `/web/documents/imprimes` : cases à cocher des classes (« Toutes »), tableau d'aperçu, alertes, « Télécharger le PDF (n pages) », mode d'emploi de main en 6 étapes. « Dimensions du bac » replié, réservé à `referentiel.gerer`. Pas de mobile.

### 1.6 Cas limites et tests
- Plus de 48 élèves : alerte rouge avec les noms sans encoche, et case « Second bac » (feuilles 3 et 4), sans renommer la classe comme sur main.
- Homonymes : une encoche chacun. Classe vide : pas de page, signalée. Élève arrivé depuis : réimprimer ; la date d'édition figure dans la marge haute.
- Tests purs : position des rangs 0, 11, 12, 23, 24, 47 (reprendre les valeurs de `app/lib/masques/masques.test.ts`) ; ouverture centrée ; nom long ; nom accentué et non latin ; capacité dépassée ; modèle impossible.
- Tests base : cloisonnement, professeur de groupe refusé, élève protégé jamais nommé.

**Hors V1** : dépôt d'un fichier Excel, plusieurs modèles de bac dans un établissement, éditeur graphique, étiquettes autocollantes.

---

## 2. Anniversaires du jour et de la semaine

### 2.1 Existant
- main [F] : jour et 7 jours ; élèves et personnel ; ni date ni âge renvoyés ; 29 février fêté le 28 les années non bissextiles ; agent de maintenance seul : pas d'élèves ; parents et élèves : aucun accès.
- ENT [F] : `ent_eleve.date_naissance` avec `_precision` et `_statut`. **Aucune date de naissance du personnel** : la migration 352 l'exclut volontairement de la fiche agent.
- Accueil « Aujourd'hui » composé par le serveur : `ent-db/portail.rs`, tuiles `TuilePortail`.

### 2.2 Migration 7000 `anniversaires`
- `ent_agent_anniversaire` : `etablissement_id`, `agent_id` (clé primaire composée), `jour` 1–31, `mois` 1–12, contrôle du couple (29/02 admis), `saisi_par`, `maj_le`. **Jamais l'année** : l'âge ne peut pas fuiter. Purge avec la fiche agent.
- `ent_anniversaire_retrait` : `etablissement_id`, `eleve_id` ou `agent_id` (exactement un), `demande_par`, `cree_le`. Sa présence masque la personne partout.

### 2.3 Service `ent-db/anniversaires.rs`
- Fonctions pures dans `crates/domain-eleve/src/anniversaire.rs` : `jours_fetes(date) -> Vec<(mois, jour)>` et `semaine(debut) -> [date; 7]`.
- Élèves : scolarisés au jour demandé, non fusionnés, `precision = 'jour'`, statut non `contestee`, sans retrait, **jamais un élève protégé, quel que soit le lecteur**. Classe affichée.
- Personnel : agent avec engagement en cours, non fusionné, sans `identite_restreinte`, sans retrait. Fonction affichée si elle existe.
- Le jour courant vient de `aujourdhui_etablissement`, jamais d'UTC.
- Réponse : prénom, nom, classe ou fonction, rangés par jour. **Aucune date de naissance, aucun âge, aucune mention « 18 ans ».**

| Route | Droit |
|---|---|
| `GET /anniversaires?du=AAAA-MM-JJ&jours=1..7` | `personnels.annuaire` (tout le personnel) |
| `PUT` / `DELETE /anniversaires/moi` `{jour, mois}` | l'agent lui-même |
| `PUT` / `DELETE /anniversaires/agents/{id}` | `personnels.gerer` |
| `POST /anniversaires/agents/import` (collage « Nom ; Prénom ; JJ/MM ») | `personnels.gerer`, aperçu puis confirmation |
| `PUT` / `DELETE /anniversaires/retraits/{eleves\|agents}/{id}` | `eleves.scolarite.gerer` ou `personnels.gerer` ; soi-même pour un agent |

L'import accepte une date complète mais **ne garde que le jour et le mois** ; rapprochement par nom et prénom, les ambigus sont listés, jamais devinés.

### 2.4 Réglages
- `anniversaires.eleves` (oui) ; `anniversaires.personnel` (oui).
- `anniversaires.eleves_tout_le_personnel` (**non**) : par défaut chacun voit les élèves de son périmètre, comme pour le trombinoscope. Oui = règle de main. **Écart assumé avec main**, à signaler à Florian.
- Un agent sans aucun droit sur les élèves ne voit que le personnel, dans tous les cas.

### 2.5 Écrans
- Tuile « Anniversaires » de l'accueil web : aujourd'hui, puis « Cette semaine ». Pas de tuile s'il n'y a rien. Le vendredi, le week-end est ajouté sous « Ce week-end ».
- Page `/web/anniversaires` : semaine, précédente et suivante, impression.
- `modules/personnels_moi` : « Mon anniversaire (jour et mois) » et « Ne pas l'afficher ». Fiche élève : case « Ne pas afficher l'anniversaire ».
- Mobile : une ligne sur l'accueil du personnel. Pas de notification.

### 2.6 Tests
29 février (2027, 2028, 2100) ; semaine à cheval sur deux années ; élève protégé, sorti, à date incertaine ; agent parti ; retrait ; parent et élève refusés ; professeur limité à ses élèves ; test qui échoue si la réponse contient une année de naissance, `age` ou `date_naissance`.

**Hors V1** : message automatique, cadeau, anniversaires visibles des familles ou des élèves, ancienneté.

---

## 3. Échéances réglementaires du bâtiment (I-026)

### 3.1 Existant et frontières
- Socle 14 [F] : alertes et exercices (`ent_accueil_alerte.exercice`, migration 2282). **AC5 (registre de sécurité et rappels d'exercices) est à faire : ce lot le réalise.**
- Socle 44 [F] : demandes d'intervention (`ent_materiel_intervention`). Une réserve de contrôle peut en ouvrir une.
- Socle 48 [F] : contrats fournisseurs avec échéancier, préavis et reconduction (`ent_cg_contrat`). **Ne pas les ressaisir** : l'écran les lit si le lecteur en a le droit ; un contrôle peut désigner son contrat.
- Modèle à suivre : échéances du personnel (`ent-db/paie_rh6.rs`, nature `rh.echeance_proche`, file `rh.echeances`).
- Bâtiments : `ent_batiment` (migration 337).

### 3.2 Migration 7001 `batiment_echeances`
**`ent_bat_controle`** (ce qui revient) : `id`, `etablissement_id`, `batiment_id` nul = tout le site, `famille` (`incendie`, `electricite`, `ascenseur`, `gaz_chauffage`, `cuisine`, `eau`, `air`, `amiante_radon`, `aires_sport`, `commission`, `assurance`, `contrat`, `exercice`, `autre`), `modele_code` nul si ajouté à la main, `libelle` (1–160), `periodicite_mois` nul = une seule fois, `prochaine_le` nul = « à dater », `rappel_jours` (défaut 60, 0–365), `responsable_user_id`, `prestataire_libelle`, `cg_contrat_id`, `reference_texte`, `actif`, `version`, auteur et dates.

**`ent_bat_passage`** (ce qui a été fait, **ajout seul**) : `controle_id`, `fait_le`, `resultat` (`conforme`, `reserves`, `non_conforme`, `avis_favorable`, `avis_defavorable`, `sans_objet`), `intervenant`, `reserves` (2 000 caractères), `prochaine_calculee`, `alerte_id` (lien vers un exercice), `corrige_passage_id`, auteur, date. Une erreur se corrige par un nouveau passage.

**`ent_bat_reserve`** : `passage_id`, `libelle`, `a_lever_le`, `etat` (`ouverte`, `levee`), `levee_le`, `levee_par`, `intervention_id` (socle 44).

**`ent_bat_piece`** : même forme que `ent_sortie_piece_jointe` (6933), rattachée à un contrôle ou à un passage ; retrait daté, jamais effacé.

### 3.3 Catalogue de départ (`ent-db/batiment_modeles.rs`)
Liste proposée à la première ouverture, cases cochées selon les équipements (« Avez-vous : ascenseur, cuisine, gaz, gymnase, internat ? »). Périodicités **[NV]**, toutes modifiables, avec la mention « valeur indicative, à vérifier avec votre bureau de contrôle ou la commission ».

| Contrôle | Défaut |
|---|---|
| Extincteurs ; alarme incendie ; désenfumage ; éclairage de sécurité | 12 mois |
| Installations électriques | 12 mois |
| Ascenseur : entretien / contrôle technique | contrat / 60 mois |
| Chauffage et gaz ; hottes de cuisine | 12 mois |
| Légionelles (eau chaude) | 12 mois |
| Équipements sportifs, aires de jeux | 12 mois |
| Commission de sécurité | 36 mois, à ajuster au dernier procès-verbal |
| Assurances (responsabilité, bâtiment) | 12 mois |
| Exercices d'évacuation / PPMS | 2 / 1 par année scolaire |
| Amiante, radon | à dater, sans périodicité par défaut |

### 3.4 Règles
- **R-BAT1** Enregistrer un passage calcule la prochaine date (`fait_le` + périodicité), modifiable avant validation. Fin de mois : 31 janvier + 1 mois = dernier jour de février.
- **R-BAT2** États calculés, jamais stockés : `à dater`, `à jour`, `bientôt` (dans `rappel_jours`), `en retard`, `réserves ouvertes`.
- **R-BAT3** ScolIA **ne dit jamais « conforme à la réglementation »** : il dit ce qui a été saisi et quand.
- **R-BAT4** Un exercice du socle 14, une fois levé, propose un passage prérempli ; une personne le valide. Heures et comptes seulement, aucun nom d'élève.
- **R-BAT5** Un contrôle ne se supprime pas : il se désactive.
- **R-BAT6** Pièces : PDF ou image, antivirus avant écriture, lien court. Copier `voyage_piece_jointe_ajouter` (`ent-db/voyages_equipe.rs`).

### 3.5 Rappels (à-faire existant)
- Nature `bat.controle_a_faire`, socle 44, gabarit « Contrôle du bâtiment à prévoir — {date} », `Collective`, sensibilité 0, `derivee: true`, file `bat.echeances` (`batiment.gerer`), lien `/web/batiment`.
- Source dans `afaire_sources.rs` : contrôles actifs dont `prochaine_le <= ent_aujourdhui_etab + rappel_jours`, et réserves dont la date de levée est à moins de 30 jours. Destinataire : `responsable_user_id` s'il est encore membre du personnel, sinon la file. **La tâche se ferme seule** quand le passage est enregistré (rapprochement existant).
- Aucun envoi à l'extérieur.

### 3.6 Droits et routes
Nouveaux droits : `batiment.lire`, `batiment.gerer` (portée établissement). Défaut : gérer = Admin, Direction, Administratif ; lire = les mêmes. `batiment.gerer` accorde `batiment.lire`. Un agent technique le reçoit par un rôle paramétré.

| Route | Droit |
|---|---|
| `GET /batiment/controles?etat=&batiment=` | lire |
| `POST /batiment/controles`, `PUT /batiment/controles/{id}` | gérer |
| `GET /batiment/modeles`, `POST /batiment/modeles/appliquer` | gérer |
| `POST /batiment/controles/{id}/passages` | gérer |
| `POST /batiment/reserves/{id}/lever`, `POST /batiment/reserves/{id}/intervention` | gérer |
| `POST …/pieces`, `DELETE /batiment/pieces/{id}` | gérer |
| `GET /batiment/pieces/{id}` | lire |
| `GET /batiment/registre.pdf?du=&au=` | lire |

Écritures avec clé d'idempotence (`ent-api/idempotence.rs`) et `version` attendue sur le `PUT`.

### 3.7 Écran `/web/batiment`
- En tête : « En retard », « Dans les 60 jours », « Réserves à lever », « À dater ».
- Liste par famille, filtre par bâtiment ; geste principal « C'est fait » (date, résultat, pièce, prochaine date proposée).
- Onglet « Registre » : passages et pièces par période, PDF daté pour la commission. Onglet « Contrats » : `cg_contrats_a_echoir_a` si le droit comptable existe, sinon absent.
- Tuile de la direction (`portail_direction.rs`) : en retard et proches, en nombre.
- Mobile : rien de neuf ; la tâche apparaît déjà dans « À faire » (lien web).

### 3.8 Tests
Calcul des dates (fin de mois, 29 février) ; états aux bornes ; passage ajouté = tâche fermée ; responsable parti = file ; modèles appliqués deux fois sans doublon ; passage non modifiable en base ; pièce d'un autre établissement = 404 ; professeur refusé ; bâtiment fermé = contrôles signalés, pas supprimés.

**Hors V1** : lecture automatique des rapports, plan du bâtiment, DUERP, commande au prestataire, rappels par SMS, appel d'évacuation en temps réel (I-025).

---

## 4. Copilote du calendrier annuel (I-029)

### 4.1 Existant et choix
- L'à-faire [F] sait ouvrir, fermer, escalader et relancer (`afaire.rs`, `afaire_files.rs`, `afaire_sources.rs`).
- Les règles d'établissement du socle 31 (`regles_auto.rs`) partent d'un **fait sur un élève** ; une échéance annuelle n'a pas d'élève. On ne les détourne pas.
- `ent-db/copilote.rs` est l'assistant de questions : ne pas réutiliser ce nom. Module : **`annee_jalons.rs`**. Titre à l'écran : « Calendrier de l'année ».
- Dates déjà connues de la base : `cns_conseil.debut`, `ent_periode`, `ent_inscription_campagne`, `ent_annee_scolaire`, `ent_calendrier_evenement`.

### 4.2 Migration 7002 `annee_jalons`
**`ent_jalon`** : `id`, `etablissement_id`, `annee_id`, `modele_code` nul si ajouté à la main, `libelle` (1–160), `consigne` (500), `lien` (chemin commençant par `/web/`), `date_echeance` nulle = « à dater », `date_origine` (`calculee`, `saisie`, `reconduite`), `avance_jours` (défaut 14, 0–120), `fonction` (`direction`, `secretariat`, `vie_scolaire`, `comptabilite`, `orientation`, `examens`), `responsable_user_id`, `actif`, `fait_le`, `fait_par`, `version`, dates. Unique `(etablissement_id, annee_id, modele_code)`.

**`ent_jalon_etape`** : `jalon_id`, `rang`, `libelle`, `fait_le`, `fait_par` (« ce qui reste à faire », 15 au plus).

**`ent_jalon_journal`** (ajout seul) : créé, daté, déplacé, fait, rouvert, désactivé.

### 4.3 Modèles fournis (`ent-db/annee_jalons_modeles.rs`)
Chaque modèle : code stable, libellé, degré et secteur concernés, fonction, avance, date (`Calculee` ou `ASaisir`), lien, étapes, preuve de fin éventuelle.

| Modèle | Date | Fonction |
|---|---|---|
| Préparer la rentrée ; bascule d'année | début d'année − 45 j | direction |
| Vérifier les emplois du temps | début d'année − 10 j | direction |
| Fiches de rentrée à relancer | début d'année + 21 j | secrétariat |
| Élections des parents ; première réunion des instances | à saisir | direction |
| Saisie des notes close, par période | fin de période − 7 j | direction |
| Conseils de classe à planifier, par période | fin de période − 21 j | direction |
| Bulletins à publier, par période | dernier conseil + 5 j | secrétariat |
| Inscriptions aux examens (DNB, bac, CAP, BTS) | à saisir | examens |
| Aménagements d'examens à déposer | à saisir | examens |
| Affelnet ; Parcoursup (vœux, fiches Avenir) | à saisir | orientation |
| Ouvrir puis clore les réinscriptions | campagne, sinon à saisir | secrétariat |
| Remontées au rectorat (constat de rentrée) | à saisir | secrétariat |
| Budget à préparer ; clôture de l'exercice | à saisir | comptabilité |
| Tarifs de l'année suivante (privé) | à saisir | direction |

**Aucune date nationale n'est codée en dur** : elles changent chaque année et selon l'académie. Une date non saisie donne une seule tâche « Dates de l'année à compléter ({nombre}) ».

### 4.4 Règles
- **R-JAL1** À la création d'une année (ou au premier affichage), les modèles applicables sont proposés selon `ent_etablissement_profil` (degrés, secteur, types). La direction coche ; rien n'est créé sans ce geste.
- **R-JAL2** Une date `calculee` suit sa source chaque nuit ; une date `saisie` n'est **jamais** déplacée : l'écart est affiché avec « Reprendre la date calculée ».
- **R-JAL3** Preuve de fin automatique si elle est certaine, par exemple conseils tous planifiés ou campagne ouverte. Sinon, une personne coche « Fait ».
- **R-JAL4** Un jalon passé et non fait reste visible « en retard » ; il ne bloque rien et n'accuse personne.
- **R-JAL5** Année suivante : jalons à la main et réglages (avance, responsable, désactivés) reconduits ; dates `saisie` remises « à dater », avec l'ancienne date en rappel.
- **R-JAL6** Le copilote **n'exécute aucune action** (ni ouverture de campagne, ni envoi).

### 4.5 À-faire
- Nature `annee.jalon`, socle 29, gabarit « {libelle} », `Var::Libelle`, `Collective`, `derivee: true`, sensibilité 0, lien `/web/calendrier-annee`. Le libellé est saisi par un gestionnaire ; l'écran rappelle « pas de nom de personne ».
- Nature `annee.dates_a_completer`, gabarit « Dates de l'année à compléter ({nombre}) », un objet par année.
- Six files `annee.<fonction>`, dont le droit d'accès existe déjà : `direction` → `referentiel.gerer`, `secretariat` → `eleves.scolarite.gerer`, `vie_scolaire` → droit de `DroitFile::Justificatifs`, `comptabilite` → `facturation.gerer`, `orientation` et `examens` → droit de gestion du module. Une file sans membre retombe sur `dir.decisions`.
- Fenêtre d'ouverture : `date_echeance − avance_jours <= aujourd'hui`. Repousser la date hors de la fenêtre ferme la tâche, sans perte.
- Tâche de fond `annee.jalons` (quotidienne, recalcul des dates) ; automatisme **réglable** « Calendrier de l'année ». Coupé : le calendrier reste, plus aucune tâche.

### 4.6 Droits et routes
Lecture : `referentiel.lire`, personnel seulement. Écriture : `referentiel.gerer`. Cocher « Fait » : le responsable désigné, un membre de la file ou `referentiel.gerer`.

`GET /annee/jalons?annee=` ; `GET /annee/jalons/modeles` ; `POST /annee/jalons/appliquer` `{codes}` ; `POST /annee/jalons` ; `PUT /annee/jalons/{id}` ; `POST /annee/jalons/{id}/fait` et `/rouvrir` ; `POST /annee/jalons/{id}/etapes/{rang}/fait` ; `POST /annee/jalons/reconduire` `{de, vers}`.

### 4.7 Écran `/web/calendrier-annee`
Frise par mois, de la rentrée à l'été ; bandeau « À dater » avec saisie directe ; filtre « Mes échéances » ; carte : date, qui, étapes, lien « Y aller », « Fait ». Mobile : la tâche dans « À faire » ; pas d'écran.

### 4.8 Tests
Collège, lycée, école, privé : bons modèles ; appliquer deux fois sans doublon ; date calculée qui suit ; date saisie qui ne bouge pas ; bornes de la fenêtre ; fermeture automatique ; responsable parti ; reconduction ; automatisme coupé ; cloisonnement ; chaque `lien` des modèles existe dans le routeur web.

**Hors V1** : récupération automatique des calendriers officiels, tâches adressées aux familles, export ICS, dépendances entre jalons, IA.

---

## 5. Traduction des messages aux familles (I-015)

### 5.1 Existant
- Langue de la personne : `ent_personne_preference.langue`, routes `/dossier/moi/preferences` [F]. **L'écran « Mes coordonnées » ne la propose pas** (web, applis).
- 10 langues déjà définies : `ent-db/ntf/gabarits.rs::Langue` (fr, en, ar, es, pt, tr, ro, uk, ru, zh). Les avis système ont leurs traductions fixes : **ne pas les traduire par IA**.
- IA : réglage et coupe-circuit `ent_ia_reglage`, liste blanche `ent_ia_fournisseur_autorise`, langues `ent_ia_langue`, exclusion d'un élève, journal, plafond, quotas [F].
- **Point d'envoi unique** : `ent-api/ia_envoi.rs::envoyer_au_modele` puis `ent_ia::envoyer` (masquage des noms et identifiants, refus santé, validation de la sortie). Un test interdit tout autre appel.
- Manques constatés [F] : les champs `aipd_attestee_le` et `reference_contrat` existent en base, mais aucun écran ni service ne les écrit ; `ia.utiliser` n'est jamais donné aux familles ; `envoyer_au_modele` impose le profil `Personnel`.

### 5.2 Principe
La traduction est une **aide à la lecture**, faite quand une personne ouvre un fil et gardée en base. Le message envoyé et stocké est toujours l'original. Donc : rien n'est traduit d'avance, un message jamais ouvert ne coûte rien, et l'échec laisse l'original lisible.

- Famille en langue X : messages de l'établissement affichés en X, bouton « Voir l'original ».
- Famille qui répond dans sa langue : son message part tel quel ; le personnel le lit **en français**, avec « Voir l'original ».
- Mention fixe, traduite d'avance dans les 10 langues : « Traduction automatique. Seul le message d'origine fait foi. »

### 5.3 Migration 7005 `messages_traductions`
**`ent_msg_traduction`** : `etablissement_id`, `message_id`, `message_version`, `langue` (liste des 10), `etat` (`en_cours`, `traduite`, `inutile`, `refusee`, `echec`), `texte` (présent si et seulement si `traduite`), `motif` (code fermé), `fournisseur_code`, `modele_code`, `signalee_le`, `cree_le`. Clé primaire `(etablissement_id, message_id, message_version, langue)` ; clé étrangère vers `ent_msg` en `ON DELETE CASCADE`.

**`ent_msg_traduction_reglage`** : une ligne par établissement, `actif` **faux par défaut**, `automatique` (vrai), `modifie_par`, `modifie_le`. Les langues proposées restent dans `ent_ia_langue`.

À compléter avec la table : `TABLES_CONTENU` de `garde_messagerie_lecture.rs`, purge M11, annulation d'un message différé (`msg_repo.rs`), extrait des droits (`droits_extrait.rs`), effacement (`conservation_effacement_ent.rs`).

### 5.4 Ce qui n'est jamais envoyé (contrôlé par le serveur, dans cet ordre)
1. Réglage coupé, IA coupée, clé Mistral absente, fournisseur non autorisé, `reference_contrat` vide ou analyse d'impact non attestée.
2. Fil de sensibilité `C3`, fil d'une boîte C3 (infirmerie, psychologue, assistante sociale), fil fermé au lecteur.
3. Mot à signer (`ent_msg_mot.signature_requise`), carte de document, pièce jointe : **jamais traduits** (R-INC24). L'écran dit « Document à lire en français ; demandez de l'aide à l'établissement ». Sont exclus de même les messages dont le `type` n'est pas du texte ordinaire.
4. Élève du fil exclu de l'IA (`ia_exclus_parmi`), ou élève exclu nommé dans le texte.
5. Message qui parle de santé, de besoins particuliers ou de suivi social.

**Point délicat : le filtre de santé actuel ne connaît que le français** (`ent-ia/src/envoi.rs::SANTE`). Un parent qui écrit en turc passerait au travers. Le lot ajoute `ent-ia/src/sante_langues.rs`, un lexique par langue pour les 9 autres ; recherche par inclusion pour l'arabe et le chinois, par début de mot ailleurs. **Tous** les lexiques sont appliqués à tout texte, quelle que soit la langue annoncée. Une langue sans lexique n'est pas proposée.

Limites à écrire dans l'analyse d'impact : un lexique n'est pas exhaustif ; un nom écrit en arabe, en cyrillique ou en chinois n'est pas reconnu par le masquage. En conséquence, un message **entrant** en écriture non latine n'est traduit que si l'option « Traduire aussi les réponses en écriture non latine » est cochée (colonne `non_latin` de la table de réglage, **fausse** par défaut).

### 5.5 Service
- `crates/ent-ia/src/tache.rs` : tâche `message.traduire`, classe `Standard`, `avec_modele`, non dégradable, profils `Personnel` et `Responsable`. La capacité déclarée au registre (`messagerie.message.traduire`) est de lecture, C2, sans élargir aucun droit.
- `ent-db/msg_traductions.rs` :
  - `traduction_ouverte(etab)` : porte dédiée (point 1 ci-dessus, et plafond mensuel). **On ne donne pas `ia.utiliser` aux familles** : la traduction est un service de la messagerie, pas l'assistant ; la formation obligatoire du personnel ne s'y applique pas.
  - `reserver_traduction(etab, acteur, message, langue)` : revérifie l'accès au fil **comme la lecture du fil**, applique 2 à 5, insère `en_cours`. Un conflit de clé signifie « déjà en cours ou faite » : un seul appel payant.
  - `poser_traduction(…)` ; une ligne `en_cours` de plus de 2 minutes est reprise.
- `ia_envoi.rs` : ajouter le profil et les sources à `Demande` ; le contenu reste une donnée encadrée, jamais une consigne.
- Consigne fixe : traduire fidèlement, ne rien ajouter ni résumer, garder les jetons, les dates et les nombres en chiffres occidentaux ; répondre `DEJA` si le texte est déjà dans la langue voulue (état `inutile`).
- Longueur : `MAX_JETONS_SORTIE` vaut 1 024. Découper par paragraphes en segments de 1 200 caractères, 6 au plus ; au-delà, `refusee` (`trop_long`). Transmettre `motif_arret` à `ReponseModele` ; s'il vaut `length`, la traduction entière est un échec : **jamais de texte tronqué**.
- Quota : celui de la personne (`quota_famille_jour`, 20). Automatique pour les 5 derniers messages non traduits ; les autres par le bouton.

### 5.6 Routes

| Route | Effet |
|---|---|
| `GET /messages/fils/{id}` | inchangée, avec un champ facultatif par message : `traduction {langue, etat, texte, motif}` pour la langue du lecteur. `corps` reste **toujours** l'original |
| `POST /messages/fils/{fil}/messages/{id}/traduction` `{langue}` | traduit ou rend l'existante ; `GET` n'appelle jamais le modèle |
| `POST …/traduction/signaler` | « Cette traduction est fausse » : masque la traduction pour tous, compte dans les réglages |
| `GET` / `PUT /messagerie/traduction/reglage` | lire : personnel ; écrire : `ia.parametrer` |
| `PUT /ia/fournisseur` (existante) | ajoute `reference_contrat` |
| `POST /ia/attestation-aipd` | date et auteur, droit `ia.parametrer`, réservé à la personne désignée (délégué à la protection des données) |

Langue du lecteur : `ent_personne_preference.langue` ramenée à sa base (`fa-AF` → `fa`) ; français pour le personnel ; vide ou `fr` pour une famille = aucune traduction. Un élève majeur a les droits d'une famille ; un élève mineur : hors V1.

### 5.7 Écrans
- « Mes coordonnées » (web, Android, iOS) : « Langue des messages », noms écrits dans leur langue (« العربية », « Türkçe »). Le secrétariat peut la régler sur la fiche, comme aujourd'hui.
- Fil : texte traduit d'abord, « Voir l'original » / « Voir la traduction », mention fixe, sens droite à gauche pour l'arabe (`dir` et `lang` sur le bloc). En attente : l'original avec « Traduction en cours ».
- Refus : l'original avec une phrase simple, traduite d'avance : « Ce message n'est pas traduit automatiquement. Contactez l'établissement. » **Le motif santé n'est jamais affiché.**
- Personnel : sous sa zone de réponse, « Cette famille lit en turc : phrases courtes ». Sujet disciplinaire : « à faire vérifier » (CM-77).
- Réglages de l'IA : case « Traduire les messages des familles », langues, conditions manquantes en clair (« Contrat du fournisseur : à renseigner »).
- Mobile : indispensable, les familles lisent sur leur téléphone. `MessagerieFamille.kt` et `.swift`, `MesCoordonnees`. Les anciennes versions ignorent le nouveau champ.

### 5.8 Tests
- Sans clé, sans contrat, sans attestation, réglage coupé : aucun appel (fournisseur espion, compteur à 0).
- Fil C3, mot à signer, pièce, élève exclu : aucun appel, original intact.
- Santé en français et dans les 9 langues : au moins 10 phrases par langue, aucun appel.
- Lecteur sans accès : 404, même si la traduction existe. Parent sous interdiction : rien.
- Deux ouvertures simultanées : un seul appel. Message corrigé : nouvelle version retraduite. Message retiré : traduction masquée.
- Sortie tronquée, nombre inventé, consigne glissée dans le message : traduction rejetée.
- Purge, extrait et effacement suivent le message. `un_seul_point_d_envoi` reste vert.

**Hors V1** : interface complète traduite, annonces et cahier de textes, pièces et documents, brouillon rédigé dans la langue de la famille, voix, autres langues que les 10.

**Avant toute mise en service** : contrat Mistral (sans réutilisation, hébergement européen), analyse d'impact, relecture des lexiques et mentions par des locuteurs. Le code peut être versé avant : il reste coupé.

---

## 6. Simulateur d'effectifs et de moyens à 3-5 ans (I-024)

### 6.1 Existant
- Effectifs par niveau et par année : `ent_eleve_scolarisation` + `ent_eleve_inscription` (`niveau_id`, `redoublement`, `etat`) ; requêtes modèles dans `ent-db/pilotage_pi4.rs` (`effectifs.au_jour`, `inscription_a`) [F].
- Divisions : `ent_classe` ; heures : `ent_service_enseignement.heures_hebdo`, `matiere_id`, `classe_id` / `groupe_id` [F].
- Pré-inscriptions : dossiers et offres du socle 3. Droits : `pilotage.lire` et `pilotage.parametrer`, direction seule par défaut [F].
- Aucun simulateur dans l'ENT ; les deux simulateurs de main portent sur les tarifs et les fournitures.

### 6.2 Migration 7010 `simulateur_moyens`
**`ent_sim_scenario`** : `id`, `etablissement_id`, `libelle`, `annee_base_id`, `horizon` (3 à 5), `reference` (vrai pour un seul), `note`, `heures_poste` (défaut 18, 1–40), `marge_heures_pct` (défaut 0), `archive_le`, `version`, auteur, dates.

**`ent_sim_niveau`** (point de départ **figé** et hypothèses, par scénario et niveau) : `niveau_id`, `effectif_base`, `divisions_base`, `heures_base`, `niveau_suivant_id`, `taux_montee_bp`, `taux_redoublement_bp` (points de base ; somme ≤ 10 000), `entrants_annuels`, `eleves_par_division` (défaut 30), `heures_par_division`, `origine` (`calculee`, `defaut`, `saisie`).

**`ent_sim_ajustement`** (« et si ») : `scenario_id`, `annee_rang` (1–5), `niveau_id`, `genre` (`eleves`, `divisions`, `heures`), `valeur` signée, `libelle`. Effet : `eleves` l'année indiquée puis par la montée ; `divisions` et `heures` à partir de cette année.

**`ent_sim_budget`** (facultatif, privé) : par scénario, `recette_par_eleve_centimes`, `cout_par_division_centimes`, `cout_heure_annuelle_centimes`, `evolution_pct`.

Aucun nom ni identifiant d'élève dans ces tables. Le résultat n'est pas stocké : il est recalculé.

### 6.3 Calcul (pur, `crates/domain-eleve/src/simulateur.rs`)
Pour chaque année a et niveau n, avec p les niveaux dont n est le suivant :

`effectif(n, a+1) = Σp effectif(p, a) × montée(p) + effectif(n, a) × redoublement(n) + entrants(n) + ajustements(n, a+1)`

- Calcul en millièmes d'élève, arrondi à l'affichage seulement ; jamais négatif.
- `divisions = plafond(effectif / élèves_par_division)`, 0 si l'effectif est nul, plus les ajustements.
- `heures = divisions × heures_par_division × (1 + marge) + ajustements` ; `postes = heures / heures_poste`.
- Écart annoncé par rapport à l'année de base : « −1 division, −28 h, environ −1,6 poste ».
- Argent, si rempli : `recettes − divisions × coût − heures × coût annuel`. Toujours nommé « estimation », jamais « budget ».

**Taux tirés de l'historique** (`ent-db/simulateur.rs`) : pour chaque couple d'années consécutives connues (3 au plus), suivre les mêmes élèves d'une année à l'autre et compter montés, redoublants et partis ; entrants = présents l'année suivante, absents la précédente. Moyenne pondérée par les effectifs.

- Moins de deux années, ou moins de 10 élèves dans le niveau : hypothèse par défaut **affichée comme telle** (montée 100 %, redoublement 0 %, entrants = effectif actuel pour le premier niveau de chaque cycle, 0 ailleurs).
- Niveau suivant : `ordre` immédiatement supérieur parmi les niveaux actifs, modifiable (voies professionnelles, ULIS, 3e → 2nde). Dernier niveau : sortie. Un cycle dans les flux est refusé.
- `heures_par_division` = heures des services ouverts du niveau / divisions du niveau. Les heures d'un groupe interclasse sont réparties entre les niveaux au prorata des élèves. Services sans heures : « 12 services sans heures : total sous-évalué ».

**Par matière** : heures actuelles par division × divisions projetées, comparées aux heures assurées aujourd'hui, avec l'écart en heures et en postes. Matière seulement, **aucun nom de professeur**, aucun « poste menacé » attribué à quelqu'un.

### 6.4 Droits et routes
Lire et comparer : `pilotage.lire`. Créer, modifier, archiver : `pilotage.parametrer`. Pas de nouveau droit. Le bloc argent demande en plus `facturation.pilotage` ou un droit comptable de lecture ; sinon il est absent de la réponse.

`GET /pilotage/simulateur/depart?annee=` (données et taux, lecture seule) ; `GET` et `POST /pilotage/simulateur/scenarios` ; `GET` et `PUT /…/scenarios/{id}` (la réponse contient le résultat) ; `POST /…/{id}/dupliquer` ; `POST /…/{id}/archiver` ; `GET /…/comparer?ids=a,b,c` (3 au plus) ; `GET /…/{id}/export.csv`.

Le `PUT` remplace niveaux, ajustements et budget en une transaction, avec `version` attendue. 50 scénarios actifs au plus.

### 6.5 Écran `/web/pilotage/simulateur`
1. **Départ** : effectifs, divisions et heures par niveau, avec l'origine de chaque hypothèse.
2. **Hypothèses** : tableau modifiable, gestes prêts (« 30 élèves de moins en 6e », « Fermer une classe », « Ouvrir une option de 3 h », « 28 par classe »).
3. **Résultat** : tableau niveaux × années, une courbe d'effectif total, écarts en clair. Un tableau accompagne toujours la courbe.
4. **Comparer** : 2 ou 3 scénarios côte à côte. Impression et CSV.

Bandeau permanent : « Projection à partir de vos hypothèses, pas une prévision ». Premier scénario « Si rien ne change » créé d'un clic. Pas de mobile.

### 6.6 Cas limites et tests
- Année de base sans inscriptions, une seule année d'historique, niveau supprimé ou créé, classe sans niveau (listée à part), double inscription, élève parti puis revenu, établissement à un seul niveau.
- Tests purs : 4 niveaux sur 5 ans contre un calcul fait à la main ; arrondis ; conservation (montés + redoublants + partis = effectif) ; ajustement propagé ; cycle refusé ; effectif nul.
- Tests base : taux d'un jeu semé, scénario figé inchangé quand la base bouge, cloisonnement, professeur et secrétariat refusés, bloc argent absent sans droit, aucun identifiant d'élève dans la réponse, version périmée = 409.

**Hors V1** : démographie du secteur (source à trouver), calcul officiel de la dotation, masse salariale réelle, options et spécialités fines, internat et cantine, IA.

---

## 7. Lots, ordre et points à signaler

| Lot | Contenu | Migrations | Taille | Dépend de |
|---|---|---|---|---|
| **A — Utile tout de suite** | 1 Masques, 2 Anniversaires, 6 Simulateur | 7000, 7010 | moyenne | rien |
| **B — Échéances et calendrier** | 3 Bâtiment, puis 4 Calendrier annuel | 7001, 7002 | grande | rien ; B seul touche `afaire*.rs` |
| **C — Traduction** | 5, serveur puis web puis applis | 7005 | grande | contrat et analyse d'impact pour l'activer, pas pour le coder |

A et B peuvent avancer en parallèle. Fichiers partagés à risque de conflit : `actions.rs` (B seul), `registre_donnees.rs`, `structure_etab.rs` (A seul), `web-app/lib.rs`, `navigation.rs`. C exige une contre-revue de sécurité ciblée.

Une migration de numéro inférieur versée après une plus haute ne pose pas de problème : l'ordre versé est figé, les nouvelles passent après (règle 38). Aucune des cinq ne dépend d'une autre.

**À signaler à Florian, sans attendre de réponse**
1. Anniversaires : par défaut, un professeur voit ceux de ses élèves, pas de toute l'école comme sur main ; une case l'élargit. Ceux du personnel sont à saisir ou à importer (jour et mois seulement).
2. Bâtiment : les périodicités proposées doivent être vérifiées par un professionnel.
3. Traduction : un message qui parle de santé ne sera pas traduit, même une simple « maladie ». C'est le prix de la règle demandée.
4. Traduction : rien ne s'active sans contrat Mistral, analyse d'impact et accord de l'établissement.
