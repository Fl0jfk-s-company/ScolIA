# Socle 42 « Sorties et voyages » — paquet L22, second morceau (V8, V9, V11 hors argent, V13, V15) : livraison

Branche `claude/voyages-l22b-597h8v`, empilée sur la PR 768 (premier morceau, document 70). **Statut : implémenté ; le serveur compile et passe clippy `-D warnings` en local ; tous les tests de base de données sont exécutés par la CI seulement** ; non validé par Florian, non prêt pilote. Aucun écran ni mobile pour ces lots : seulement le serveur (routes JSON ci-dessous). Les facturations et factures fournisseurs (argent) restent reportées.

Règle suivie pour chaque point de droit incertain : option la plus prudente par défaut, réglable par l'établissement, et question notée pour le juriste dans les sections « Questions pour le juriste » ci-dessous.

Migrations 7411 (premier degré), 7413 et 7414 (FIJAIS et historique de son réglage), 7415 et 7416 (étranger), 7418 (purge dossier), 7419 (pièces du bilan), 7420 (lien prestataire ↔ fournisseur) ; les numéros 7412, 7417 et 7421 ne sont pas utilisés.


---

## Fragment V8a (suite) : premier degré et note d'organisation DSDEN

Conception : `42_SORTIES_VOYAGES.md` §5.3, §5.6, §8.2, §8.3 ; suite de `42_VOYAGES_V8A_LIVRAISON.md` (délibération du CA). Migration **7411**.
**Statut : implémenté, non compilé par l'auteur du lot (compilation et tests de base par l'assembleur/CI)** ; non validé par Florian, non prêt pilote.

## Livré

- **Module pur** `ent-db/src/voyages_premier_degre.rs` (tests unitaires natifs) : taux d'encadrement (maternelle 2 jusqu'à 16 puis +1 par tranche entamée de 8 ; élémentaire sans nuitée 2 jusqu'à 30 puis +1 par 15 ; élémentaire en voyage 2 jusqu'à 24 puis +1 par 12 ; classe mixte = taux maternelle ; sortie école-collège du cycle 3 = taux élémentaire), exception de proximité d'une demi-journée (même jour civil à Paris, 4 h 30 au plus), délais en jours calendaires (3 jours ; 15 jours frontalier), échéances de l'IEN (dossier 28 j France / 42 j étranger ; réponse 15 j / 28 j), liste des pays frontaliers dans le code.
- **Application** `voyages_premier_degre_repo.rs` : le degré est lu sur le profil d'établissement (socle 5, `ent_etablissement_profil.degres`) : « premier » seul = règle appliquée ; établissement mixte = appliquée si les élèves de la sortie sont dans des classes à niveau PS à CM2 ; réglage `application` = `auto` / `oui` / `non` (correction manuelle).
  - Taux : vérifié à la **confirmation de la liste** (donc avant `prete`) et à l'autorisation si la liste est déjà confirmée. Adultes comptés = responsable + encadrants (les « non comptés » sont exclus) ; enseignant = responsable ou agent de fonction « enseignement ».
  - Délai du directeur (sortie sans nuitée) et **réponse de l'IEN** (voyage) : vérifiés à l'**autorisation**.
  - Chaque règle bloquante est rendue **avertissement** par une case du réglage (`taux_bloquant`, `delai_bloquant`, `ien_reponse_bloquante`, tous vrais par défaut) ; l'avertissement est écrit au journal (`premier_degre_avertissement`, sans nom). L'exception de proximité rend le taux non bloquant.
  - **Suivi de l'IEN** : dépôt, réponse favorable/défavorable, ajout seul, saisi par la direction ; un retard seul ne bloque jamais, seule l'absence de réponse favorable (ou un refus) peut bloquer. Aucun flux automatique.
- **Note d'organisation** : PDF serveur (`voyages_pdf`), direction seule (`voyages.valider`), état `a_autoriser` à `en_cours` ; accompagnateurs (nom, fonction, téléphone), déplacements (étapes du programme), élèves (nom, prénom, date de naissance, téléphone d'UN responsable : lien actif avec autorité parentale d'abord). **Non conservée** (régénérable à l'identique) ; chaque génération = une ligne de journal `note_organisation_generee` (effectifs, aucun nom). Trace « transmise à la DSDEN le … » = geste humain, ajout seul, rien n'est envoyé. Les champs manquants sont écrits « à renseigner ».

## Non couvert

- Pas d'écran (serveur seulement). Pas de blocage du départ (`voyages_appel`) sur le taux ; le taux est contrôlé à la liste et à l'autorisation uniquement.
- Le niveau d'un élève est celui de sa classe (`ent_ecole_classe_niveau`, sinon `ent_classe.niveau`) ; une classe sans niveau reconnu rend le taux incalculable (bloquant/avertissement comme un écart).
- Les sorties régulières autorisées en début d'année ou de trimestre, l'autorisation de l'IEN des sorties avec nuitée au-delà du suivi, l'accueil mixte des élèves de collège, le FIJAIS (autre lot) ne sont pas traités ici.
- Pas de notification ni d'envoi à la DSDEN (R-SV3).

## Questions pour le juriste

1. L'exception « sortie de proximité d'une demi-journée au plus » : contenu exact (adulte unique ? qui décide ?). Choix prudent : le taux devient un simple avertissement ; seuil de demi-journée fixé à 4 h 30 le même jour.
2. Pays frontaliers : liste = Belgique, Luxembourg, Allemagne, Suisse, Italie, Monaco, Espagne, Andorre (frontières terrestres métropolitaines). Guyane/Suriname/Brésil, Saint-Martin non inclus.
3. Délai de 3 jours « avant » : comptés en jours calendaires entre le jour d'autorisation et le jour de départ ; un jour plein d'écart ? Choix retenu : départ − autorisation ≥ 3.
4. Réponse de l'IEN exigée avant autorisation d'un voyage : bloquant par défaut (prudent), réglable. Sortie sans nuitée à l'étranger traitée comme frontalière (15 jours).
5. Une note d'organisation est-elle exigée aussi pour le premier degré public (via l'IEN) et pour le privé (organisme de gestion) ? Ici elle est possible pour toute sortie à partir de `a_autoriser`.
6. Téléphone « d'urgence » de l'accompagnateur : son téléphone personnel (`ent_personne.telephone`), pas le contact de proche.

## Routes ajoutées (`crates/ent-api/src/voyages_v8.rs`)

| Route | Droit |
|---|---|
| `GET /voyages/premier-degre/reglage` | `voyages.valider` |
| `PUT /voyages/premier-degre/reglage` (`application`, `taux_bloquant`, `delai_bloquant`, `ien_reponse_bloquante`) | `voyages.valider` |
| `GET /voyages/{id}/premier-degre` (taux, délai, IEN, historiques, `destination_a_corriger`) | porteur, `voyages.valider`, `voyages.autoriser` |
| `POST /voyages/{id}/premier-degre/cycle3` (`{oui}`) | porteur ou `voyages.valider` |
| `POST /voyages/{id}/ien-suivi` (`evenement` : `depose`, `reponse_favorable`, `reponse_defavorable` ; `le` ; `reference`) | `voyages.valider` |
| `GET /voyages/{id}/note-organisation` (PDF) | `voyages.valider` |
| `POST /voyages/{id}/note-organisation/transmission` (`transmise_le`, `reference`) | `voyages.valider` |

Gardes ajoutées dans `Commande::Autoriser` et `Commande::ConfirmerListe` (`voyages_repo.rs`).

## Compteurs

`Action::TOUTES` inchangé. 4 tables avec RLS (migration 7411 : `ent_sortie_premier_degre_reglage`, `ent_sortie_premier_degre`, `ent_sortie_ien_suivi`, `ent_sortie_dsden_transmission`), déclarées au registre des données ; aucune ne porte `eleve_id` (pas de règle de fusion). Tests : `tests_voyages_v8_premier_degre.rs` (5 tests de base) + tests unitaires du module pur.

---

## Lot V8-b : honorabilité des accompagnateurs (FIJAIS) — VOY-153, CV-28

Migration `7413_voyages_fijais.sql`. Module `ent-db/src/voyages_fijais.rs`. Tests `tests_voyages_v8b.rs` (CI seulement).
Niveau : implémenté et relu, **non compilé ni testé** (l'assembleur compile).

## Livré
- **Suivi** par accompagnateur et par sortie (`ent_sortie_fijais_suivi`) : `a_demander` → `accord_recueilli` → `liste_transmise`
  (case « contrôle demandé le », direction) → `avis_recu` (case « avis reçu le », direction). Dates et auteurs seulement ; le
  **résultat du contrôle n'est jamais stocké** (aucune colonne). État `exempte` (correction manuelle : personnel EN reconnu, motif court).
- **État civil complémentaire** (`ent_sortie_fijais_etat_civil` : sexe F/M, nom de naissance, premier prénom, date et lieu de
  naissance), saisi avec l'accord de la personne par la direction ou le porteur, **effacé** : à « avis reçu » (même transaction), au
  retrait d'accord, à l'exemption, et par `voyages_fijais_effacer_echus` (avis reçu / exempté / sortie close, refusée ou annulée /
  année de la sortie terminée). Trace d'effacement en ajout seul (`ent_sortie_fijais_effacement` : sortie, cause, nombre, jour,
  auteur ou système ; jamais un nom).
- **Liste DSDEN** : JSON limité aux champs exigés (+ référence et dates de la sortie), direction seule, journalisée sans nom
  (`fijais_liste_exportee`, nombre de lignes), jamais envoyée par ScolIA (R-SV3). Les personnes en `accord_recueilli` ou `liste_transmise`.
- **Garde CV-28** : réglage d'établissement `exige` (défaut prudent : **exigé, public et privé**, désactivable par la direction).
  Voyage avec nuitée, réglage actif, J-3 atteint, au moins un accompagnateur à contrôler sans avis reçu : `prête` est refusée
  (confirmation de liste, ou autorisation quand la liste est déjà confirmée) tant que la direction n'a pas posé une **dérogation
  motivée** (`ent_sortie_fijais_derogation`, ajout seul). Avant J-3 : simple état, pas de blocage.
- « À contrôler » : ligne de suivi existante (hors `exempte`), ou, sans ligne, encadrant dont l'engagement actif au départ est de
  nature bénévole / intervenant / service civique / stagiaire d'école ou d'employeur « association » / « aucun ». Un employeur
  « inconnu » n'est pas présumé extérieur ; la direction ajoute au suivi (`/suivi`) ou exempte à la main.

## Non couvert
- Branchement de `voyages_fijais_effacer_echus(etab)` dans `passages_quotidiens.rs` (assembleur) ; retourne le nombre de lignes effacées.
- Écrans, PDF de la liste, saisie par le bénévole lui-même (VOY-275, compte bénévole non fait : aujourd'hui l'accord est saisi par la
  direction ou le porteur), tâche « À faire » / avertissement J-3 poussé à la direction (l'état `alerte` est calculé, pas notifié).
- La dérogation vaut pour toute la sortie (un encadrant ajouté après n'est pas re-contrôlé) ; pas d'alerte quand la sortie est déjà `prête` et que J-3 arrive.
- Pas d'export de portabilité sur les deux tables personnelles (déclarées `perso()` seulement au registre) ; aucune règle de fusion (pas d'`eleve_id`).

## Questions pour le juriste
- **Q-V39** : le contrôle FIJAIS s'applique-t-il aux accompagnateurs du privé sous contrat ? Défaut prudent : exigé, réglable.
- Un employeur OGEC / association gestionnaire compte-t-il comme « personnel EN » ? (aujourd'hui seuls bénévole, intervenant, service
  civique, stagiaire d'école, association, sans employeur sont présumés extérieurs.)
- Durée : « jusqu'à la réponse » (§21.3) ; ici, effacement immédiat à l'avis, sinon à la clôture ou en fin d'année. Suffisant ?
- Le motif de dérogation et le journal ne doivent contenir aucun nom : consigne d'écran à afficher.
- Une dérogation est-elle opposable (responsabilité de la direction) quand un avis n'est pas revenu au départ ?

## Routes (`ent-api/src/voyages.rs`)
| Route | Droit |
|---|---|
| `GET/PUT /voyages-fijais/reglage` | `voyages.valider` |
| `GET /voyages/{id}/fijais` | `voyages.valider` ou porteur |
| `GET /voyages/{id}/fijais/liste-dsden` | `voyages.valider` |
| `POST /voyages/{id}/fijais/transmise` `{date, personnes?}` | `voyages.valider` |
| `POST /voyages/{id}/fijais/avis-recu` `{date, personnes?}` | `voyages.valider` |
| `POST /voyages/{id}/fijais/derogation` `{motif}` | `voyages.valider` |
| `POST /voyages/{id}/fijais/{pid}/suivi` | `voyages.valider` |
| `POST /voyages/{id}/fijais/{pid}/accord` `{accord_le, etat_civil}` | `voyages.valider`, porteur ou `voyages.encadrement` |
| `POST /voyages/{id}/fijais/{pid}/accord/retrait` | idem |
| `POST /voyages/{id}/fijais/{pid}/exemption` `{motif}` | `voyages.valider` |

`pid` = `personne_id` de l'accompagnateur. Aucune nouvelle action de droit.

## Compteurs
5 tables (reglage, suivi, etat_civil, effacement, derogation), toutes avec RLS et déclarées au registre (suivi et état civil `perso`) ;
le compteur RLS de `tests_rls.rs` est calculé depuis le registre. 1 migration (7413 ; 7414 non utilisée). 4 tests de base.
Fichiers partagés touchés : `lib.rs` (2 `mod`), `registre_donnees.rs` (5 lignes), `voyages_repo.rs` (2 appels de garde),
`ent-api/src/voyages.rs` (10 routes + handlers).

---

## Fragment V9 : sorties à l'étranger (OST/IST, pièces vues, AST préparée, dossier préfecture)

Migrations : **7415**, **7416** (7417 réservée, non utilisée). Code : `crates/ent-db/src/voyages_v9.rs` (règles pures + service), routes `crates/ent-api/src/voyages_v9.rs`. Tests : `crates/ent-db/src/tests_voyages_v9_etranger.rs` (base requise, CI seulement) et tests unitaires de `voyages_v9.rs`.
Statut : implémenté, **jamais compilé ni exécuté par l'auteur** (consigne : l'assembleur compile) ; non validé par Florian, non prêt pilote.

## 1. Livré

### VOY-198 : OST / IST (blocage sans dérogation)
- **Constat** : le port `personnes::opposition_sortie_territoire` du socle 4 **n'existe pas** (aucune occurrence dans le code). Le lot ajoute le minimum : table `ent_eleve_opposition_sortie` (7415), **par élève**, en ajout seul (le trigger n'autorise que le changement de `eleve_id`, pour la fusion de fiches ; règle 28 : `d(…)` dans `fusion.rs`). Une ligne « posée » : type `OST` ou `IST`, **date de la décision reçue**, fin éventuelle ; une ligne « levée » qui renvoie à la posée. **Aucun motif, aucune juridiction, aucune référence judiciaire.**
- Un participant dont l'élève a une opposition non levée qui **couvre la période** de la sortie (décision reçue au plus tard le dernier jour, fin éventuelle au plus tôt le premier jour) d'une **sortie à l'étranger** avant le départ passe à `bloque`. Aucune dérogation : ce n'est pas une exigence, c'est un surcalcul dans `recalculer` (`voyages_exigences_repo.rs`) qui force `bloque` ; `voyage_exigence_deroger` ne connaît pas ce cas.
- Recalcul **à la saisie et à la levée**, pour toutes les sorties à l'étranger à venir de l'élève (pas seulement celle de la route). Sans exigence (sortie facultative sans campagne), seul le blocage est posé, et la levée rend l'état antérieur (`inscrit` ou `pret`, lu au fait d'historique).
- **Visibilité** : l'organisateur voit « bloqué » (état du participant) sans cause ; le journal de la sortie reçoit `participant_bloque` / `participant_debloque`, sans nom ni cause ; la **direction seule** (`voyages.valider` ou `voyages.autoriser`) pose, lève et lit les oppositions.

### VOY-199 : pièce d'identité « vue »
- Table `ent_sortie_piece_vue` (7415, ajout seul) : type (`cni`, `passeport`, `titre_sejour`, `ast`, `piece_signataire`), jour vu, fin de validité si lue, agent. **Aucune copie par défaut.**
- Réglage d'établissement **`voyages.copie_identite_conservee`** (case, **décochée par défaut**, socle propriétaire 42). Coché, la route accepte une copie (`copie_base64`) : même politique de dépôt que les familles (PDF, JPEG, PNG), fichier au magasin d'objets, ligne dans `ent_sortie_piece_depot` rattachée à une pièce « technique » de la sortie (retirée dès sa création : jamais demandée ni visible des familles). Elle est **purgée par la catégorie existante `copies_identite`** (fin + 31 jours) : la purge n'est pas reprogrammée. Une seule copie par participant (une nouvelle remplace l'ancienne, qui est détruite).
- Nouvelles exigences (CHECK étendu en 7415) : **`piece_identite`** (tous les participants, bloquante : `cni` ou `passeport` couvrant le retour) et **`autorisation_sortie_territoire`** (mineurs, bloquante : `ast` **et** `piece_signataire`). Constat : le brief les croyait déjà portées par V1, ce n'était pas le cas (V1 : 4 codes). Elles sont créées pour une sortie à l'étranger au premier calcul (matrice, `actualiser`) ; pour une sortie **facultative**, seulement une fois la campagne ouverte (sinon un participant serait « prêt » sans autorisation de participation). Passent à `remplie` à la saisie de la pièce vue ; **`a_revoir`** si la pièce est vue mais périmée avant le retour (CV-23) ; **jamais dérogeables**. L'AST sans date de validité saisie vaut un an à partir du jour vu.
- Droit : porteur ou `voyages.participants`. Journal : `piece_identite_vue`, sans type ni nom.

### VOY-237 : AST pré-remplie
- `GET …/participants/{pid}/ast` (gestion) et `GET /voyages/famille/{id}/participants/{pid}/ast` (famille, via `mon_enfant` : titulaire avec autorité parentale ou élève majeur ; un majeur n'a pas d'AST) rendent un **PDF « préparé »** (moteur `voyages_pdf`, déterministe, non stocké) : identité de l'élève, date de naissance si connue, destination, dates, établissement ; titulaire, lieu de naissance, signature **à compléter** ; mention « à reporter sur le formulaire officiel » ; rappel de la copie de la pièce du signataire et de la validité d'un an. **Ni cerfa copié, ni donnée de santé.** Journal : `ast_preparee`.

### VOY-235 : dossier préfecture
- **Source manquante** (ni nationalité ni titre de séjour dans le dossier élève) : table `ent_sortie_prefecture_ligne` (7416) **par participant et par sortie** : nationalité (pays, code ISO ou adjectif), nature et numéro du titre (ensemble ou rien). Mutable (saisie, correction, effacement), en cascade avec le participant et la sortie. `ent_sortie_prefecture_transmission` : « transmis à la préfecture le » (ajout seul, date, nombre d'élèves).
- **Pays tiers** = tout ce qui n'est pas l'un des **27 États membres de l'UE** (liste dans le code : pays, ISO, adjectifs). Une nationalité non reconnue compte comme pays tiers (en cas de doute, on signale). EEE et Suisse sont donc **inclus** (voir questions).
- `GET /voyages/{id}/prefecture` (JSON : nom, prénom, date de naissance, nationalité, titre ; nombre de nationalités à saisir ; transmission ; `a_preparer`) pour la direction et `voyages.participants` ; `GET …/prefecture/pdf` (liste collective simple) **direction seule**, tracé (`prefecture_exportee`) ; `POST …/prefecture/transmission` (direction, date ≤ aujourd'hui, défaut aujourd'hui). **Rien n'est jamais envoyé.**
- **Signalement J-35** : dans `voyages_rappels_traiter` (donc le passage planifié et le déclenchement manuel), une fois par sortie (nouveau code de rappel `dossier_prefecture`, CHECK étendu en 7416) : un événement `voyages.rappel_organisateur` (porteur) et un événement `voyages.dossier_prefecture_signale` (direction : `voyages.autoriser`). Condition : sortie à l'étranger avant le départ, J-35 ou moins, **pas encore transmise**, et au moins un participant de pays tiers **ou sans nationalité saisie**. Texte fixe, sans nom ni nationalité ; **rien aux familles**.
- **Purge** : `voyages_conservation.rs`, branche `dossier`, appelle `voyages_v9::purger_dossier` (nationalité, titre, pièces vues des sorties échues). La trace « transmis le » (sans donnée d'élève) et les oppositions (par élève) restent.

## 2. Non couvert
- Aucun écran (serveur seulement). La **lecture** d'une copie conservée par un agent n'a pas de route dédiée (`voyage_piece_depot_contenu` existe pour la gestion des pièces demandées ; à vérifier qu'il sert bien les pièces « techniques »).
- Le **succès** du dépôt d'une copie n'est pas testé (le magasin d'objets du cadre de test n'est pas supposé) ; seuls le refus par défaut et la validation le sont.
- Pas de rattrapage particulier du signalement J-35 au premier démarrage (une sortie déjà sous J-35 le reçoit au premier passage, une seule fois) ; pas d'entrée dans `voyages_echeances_anciennes_omettre`.
- Les échéances de conservation (`voyage_conservation_echeances`) ne comptent pas encore les lignes V9 de la catégorie `dossier` (la purge, si).
- La nationalité est saisie à la main : pas de reprise depuis un autre socle. Pas de double nationalité (saisir la nationalité française dispense de la liste).
- Pièce du signataire : seule sa présence est notée (validité non contrôlée) ; pas de contrôle de la différence de noms élève / signataire (G2 fiche 7).
- Pas de liste de voyageurs propre au Royaume-Uni (VOY-280/281) ni de blocage de `prete` par l'AST manquante (seul le participant est concerné).
- L'OST n'est pas lue depuis le socle 4 (inexistant) : saisie directe dans ce lot, à reprendre par le port quand il sera créé.

## 3. Questions pour le juriste
1. **OST/IST et RGPD** : conserver la seule « date de décision reçue » et le type est-il suffisant et licite ? Durée de conservation (la ligne vit tant que l'élève est dans l'établissement ; l'OST dure en pratique 2 ans, l'IST fixée par le juge). Le blocage sans dérogation est conforme à C. civ. 371-6 et à F1359 (une IST ne permet le départ qu'après sa levée) ; confirmer que l'**établissement** peut appliquer une OST connue de lui (l'OST est opposée à l'autorité administrative : l'école n'est pas destinataire de la décision, elle l'apprend d'un parent).
2. **Pays tiers** : la décision 94/795/JAI vise les ressortissants de pays tiers ; les ressortissants de l'EEE et de la Suisse bénéficient de la libre circulation. Défaut prudent : tout non-UE est listé. Réglage « exclure EEE et Suisse » à prévoir si le juriste le valide.
3. **Données du dossier préfecture** : nationalité et numéro de titre de séjour sont des données sensibles de fait (origine). Durée : purge avec la catégorie `dossier` (5 ans [H]) ; une purge à `fin + 31 jours` serait plus prudente puisque la liste a été transmise. À trancher.
4. **Copie de pièce d'identité** : réglage décoché par défaut ; si coché, durée `fin + 31 jours` (raccourcissable seulement). Confirmer que la copie par un agent (et non par la famille) reste licite dans ce cadre et la nécessité d'information des familles.
5. **AST préparée** : le document n'a pas de valeur juridique tant qu'il n'est pas reporté sur le formulaire officiel ; confirmer la formulation, et que la mention du numéro du cerfa n'est pas nécessaire (non reprise ici).
6. **Validité d'un an de l'AST** sans date saisie : présomption « vue + 365 jours » ; la loi parle d'un an à partir de la signature, que l'agent ne connaît pas toujours.

## 4. Routes ajoutées (droits)

| Route | Droit |
|---|---|
| `GET/POST /voyages/{id}/participants/{pid}/opposition` | direction (`voyages.valider` ou `voyages.autoriser`) |
| `POST /voyages/{id}/participants/{pid}/opposition/levee` | direction |
| `GET /voyages/{id}/pieces-vues` | porteur, `voyages.participants`, direction |
| `POST /voyages/{id}/participants/{pid}/pieces-vues` | porteur ou `voyages.participants` (corps : `type_piece`, `vue_le?`, `valable_jusqu_au?`, `copie_nom?`, `copie_base64?` ; copie refusée si le réglage est décoché) |
| `GET /voyages/{id}/participants/{pid}/ast` (PDF) | porteur, `voyages.participants`, direction |
| `GET /voyages/famille/{id}/participants/{pid}/ast` (PDF) | titulaire avec autorité parentale sur l'enfant (contrôle serveur) |
| `PUT/DELETE /voyages/{id}/participants/{pid}/prefecture` | direction ou `voyages.participants` (corps : `nationalite`, `titre_nature?`, `titre_numero?`) |
| `GET /voyages/{id}/prefecture` | direction ou `voyages.participants` |
| `GET /voyages/{id}/prefecture/pdf` | direction |
| `POST /voyages/{id}/prefecture/transmission` | direction (corps : `transmis_le?`) |

## 5. Compteurs et fichiers partagés touchés
- `Action::TOUTES` **inchangé** (aucune nouvelle action). Tables avec RLS : base ENT **+ 4** (`ent_eleve_opposition_sortie`, `ent_sortie_piece_vue`, `ent_sortie_prefecture_ligne`, `ent_sortie_prefecture_transmission`), toutes déclarées au registre des données ; `tests_rls.rs` calcule le compte, rien à ajuster. Règle de fusion : `d("ent_eleve_opposition_sortie", &["id"])`. Paramètre d'établissement : `voyages.copie_identite_conservee`.
- Fichiers partagés modifiés (ajouts locaux) : `ent-db/src/lib.rs` (2 `mod`), `voyages_exigences_repo.rs` (`recalculer` et `recalculer_tous` en `pub(crate)`, champ `etat` lu, saut des codes V9, surcalcul OST, hook `synchroniser_etranger` dans `actualiser` et la matrice), `voyages_familles.rs` (`mon_enfant` et `LigneSortie` en `pub(crate)`), `voyages_rappels.rs` (appel de `rappels_prefecture`), `voyages_reactions.rs` (type d'événement + message), `voyages_budget.rs` (`message_rappel`), `voyages_conservation.rs` (purge `dossier`), `structure_etab.rs` (réglage), `registre_donnees.rs`, `domain-eleve/src/fusion.rs`, `ent-api/src/lib.rs` et `routes.rs` (module et routes).
- Les migrations 7415 et 7416 redéfinissent deux CHECK (`ent_sortie_exigence_code_v9_chk`, `ent_sortie_rappel_code_v9_chk`) en surensemble du précédent : un autre lot qui ajouterait un code d'exigence ou de rappel doit reprendre ces listes.

---

## Fragment V11 (pièces du bilan), V13 (prestataires partagés avec la comptabilité), V15 (catégories restantes)

Migrations : 7418, 7419, 7420 (7421 réservée, non utilisée). Code : `crates/ent-db/src/voyages_conservation.rs` (étendu), `voyages_bilan_pieces.rs`, `voyages_tiers.rs`, routes `crates/ent-api/src/voyages_v13.rs`. Tests : `tests_voyages_v13.rs` (ne tournent qu'en CI, base requise).

## 1. Livré

### V15 : conservation
- **7418** : la trace `ent_sortie_purge` accepte les huit catégories (surensemble de 7410, donc sans risque d'ordre de rejeu).
- **`autorisations_parentales`** (durée 365 j, `purge_ici` = vrai) : détruit seulement le **contenu personnel**, c'est-à-dire les scans de coupons signés (`scan_cle_objet` des faits d'exigence) `durée` jours après la **fin de l'année scolaire de la sortie**, sortie `close`, `refusee` ou `annulee`. Les faits d'exigence (en ajout seul : qui, quand, décision, empreinte) et l'état agrégé de l'exigence restent : ils servent de preuve en cas de litige et d'argent. Le fichier est marqué supprimé au registre `ent_objet` (idempotence) puis détruit du stockage après commit.
- **`dossier`** (durée 1 826 j, `purge_ici` = vrai) : 5 ans après la fin de l'année scolaire, sortie terminée : fichiers nominatifs (`liste_nominative`, `liste_officielle`, `autorisation_adulte` de `ent_sortie_document`) et pièces du bilan pédagogique (lignes, marquage des élèves et fichiers). **Jamais touchés** : budget, circulaire, devis, bons de commande, avenants, signatures, bilan chiffré, décisions de solde (pièces comptables, 10 ans). Les lignes de document (en ajout seul) restent ; leur fichier n'est plus lisible. Les participants ne sont pas anonymisés (clés étrangères, fusion de fiches) : seul le contenu nominatif est détruit.
- **`fiches_hors_ligne`** : **rien à purger ici, constaté**. La fiche d'urgence hors ligne est générée à la demande par le socle 34 (`sante_sortie_fiches_hors_ligne_for_actor`) ; seule subsiste `ent_san_sortie_fiche`, une trace en ajout seul (utilisateur, nombre de fiches, heure d'effacement) sans aucun contenu, que le socle 34 garde comme preuve d'accès à des données de santé. Après `fin + 24 h`, l'appel est refusé (test `tests_sante_s7`). Le drapeau reste `purge_ici = false` ; effacer la trace affaiblirait l'audit santé (décision à confirmer par le juriste/DPO).
- `journal_photos` n'est pas dans ce lot (purge par `voyages_journal_purger`). `pieces_comptables` ne se purge jamais.
- Les échéances (`voyage_conservation_echeances`) comptent maintenant aussi `autorisations_parentales` et `dossier`. Le passage quotidien et le geste manuel de la direction exécutent les mêmes purges (trace sans auteur pour le passage).
- Jour de référence : `ent_aujourdhui_etab` (jour de l'établissement), jamais UTC.

### V11 : pièces du bilan pédagogique (hors argent)
- Table `ent_sortie_bilan_piece` (+ `_eleve` pour le marquage interne), 7419, RLS posée, déclarées au registre des données (la première avec `fichiers(Objet)`) ; règle de fusion pour `ent_sortie_bilan_piece_eleve`.
- Le porteur (ou `voyages.valider`) joint des pièces tant que la sortie est `rentree` (avant la clôture) : PDF, PNG, JPEG, WebP, via la politique de dépôt commune (type lu sur les octets). Plafonds : **12 pièces actives** par sortie, **8 Mio** chacune.
- Droit à l'image : même règle que le journal de voyage (`photo_montrable`, rendue `pub(crate)`). Image : marquer les élèves visibles (tous participants, tous avec droit à l'image `accepte` **dès le dépôt**) ou déclarer « aucun élève identifiable » (exclusifs). Le droit est **revérifié à chaque lecture** : consentement retiré = pièce listée `montrable = false` et jamais servie. PDF : déclaration obligatoire « aucune donnée d'élève » (non vérifiable automatiquement). Métadonnées des images (GPS, EXIF) retirées avant stockage.
- Lecture : porteur et `voyages.valider` seulement. Retrait avant clôture : fichier détruit, marquage effacé, ligne gardée (qui, quand). Traces du journal de sortie : `bilan_piece_ajoutee` / `bilan_piece_retiree`, sans nom de fichier ni d'élève.
- Destruction : catégorie `dossier` (voir plus haut).

### V13 : prestataires partagés avec la comptabilité
- **Constat** : le référentiel de la comptabilité existe (socle 48, CG5 : `ent_cg_fournisseur`, migration 2967 : raison sociale, SIREN/SIRET, adresse, courriel, téléphone, catégorie d'achat, banque scellée). Il dupliquait la raison sociale et le SIREN de `ent_prestataire`. Un tiers n'a plus qu'une identité : table de liaison **`ent_prestataire_fournisseur`** (7420), lien actif unique de chaque côté, détachement tracé (ligne datée, jamais supprimée, garde par trigger), RLS posée.
- **Rien n'est copié** : les adresses électroniques vérifiées restent dans `ent_prestataire_adresse` (vérité unique, saisies par un humain), les coordonnées bancaires dans la comptabilité. « Créer le fournisseur depuis le prestataire » ne reprend que raison sociale et SIREN (ni courriel, ni téléphone, ni adresse).
- Dédoublonnage : candidats par **SIREN** puis par nom normalisé ; deux SIREN différents ne se rattachent jamais ; la création est refusée tant qu'un fournisseur (actif ou bloqué) de même SIREN ou de même nom existe : il faut le rattacher ; un fournisseur archivé ou fusionné n'accepte pas de rattachement.
- Gestes humains, journalisés à l'annuaire (`ent_journal_modif`, domaine `voyages_annuaire`) : droit `voyages.argent` **ou** `fournisseurs.gerer` pour rattacher/détacher ; **créer le fournisseur** exige en plus `fournisseurs.gerer` (appelle `cg_creer_fournisseur_a`, qui contrôle SIREN/Luhn, doublon, numérotation F000001, tiers 401000).
- Historique des commandes lisible des deux côtés : par prestataire (voyages : gestion, `voyages.prestataires` ou `voyages.valider`) ; par fournisseur (**comptabilité, lecture seule**, mêmes droits que la lecture des fournisseurs). Une ligne : numéro, référence et titre de la sortie, statut, montant, dates. Aucun nom d'élève.
- **Hors lot, volontairement** : les factures fournisseurs rattachées aux commandes de voyage (argent, socle 48) ; la fusion de deux fournisseurs (CG6) ne déplace pas encore les liens : tant qu'un fournisseur est `fusionne`, le rattachement vers lui est refusé, le lien existant reste lisible.

## 2. Non couvert
- Création du fournisseur : la fiche de la comptabilité est écrite dans sa propre transaction (numérotation, tiers), puis le lien dans une seconde. Un échec entre les deux laisse un fournisseur sans lien (rattachable ensuite, sans danger) ; il n'y a pas de transaction commune.
- Pas d'écran (serveur seulement) ; pas de téléchargement groupé des pièces du bilan.
- Pas d'anonymisation des participants à 5 ans (voir plus haut) ; pas de purge du journal de sortie (ajout seul, sans donnée d'élève).
- Un PDF joint au bilan n'est pas analysé (la déclaration du porteur fait foi).

## 3. Questions pour le juriste
1. **Autorisations parentales** : l'échéance est « fin de l'année scolaire + 365 jours » (délai de réclamation, [H]) ; confirmer la durée et que la conservation de la **trace** de la décision (sans scan) au-delà est licite.
2. **Dossier à 5 ans** : durée [H] de la conception ; confirmer, et le périmètre (liste nominative et officielle, autorisations d'adulte, pièces du bilan) ; l'archivage au-delà de 5 ans (« puis archives ») n'est pas outillé.
3. **Fiches hors ligne** : la trace d'accès (`ent_san_sortie_fiche`, sans contenu) doit-elle être purgée ? Défaut prudent : conservée (preuve d'accès à des données de santé).
4. **Pièces du bilan** : une image d'élève mineur conservée jusqu'à la purge `dossier` sert-elle bien « le bilan pédagogique » (finalité) ? Défaut : consentement effectif exigé au dépôt et à chaque lecture, destruction à 5 ans ; durée plus courte possible par l'établissement (réglable à la baisse).
5. **Prestataire / fournisseur** : le SIREN d'un prestataire personne physique (entrepreneur individuel) est une donnée personnelle ; confirmer son partage entre voyages et comptabilité (même finalité d'achat).

## 4. Routes ajoutées (`voyages_v13.rs`, fusionné dans `routes.rs` après `voyages_argent`)

| Route | Droit |
|---|---|
| `GET /voyages/{id}/bilan/pieces` | porteur, `voyages.valider` |
| `POST /voyages/{id}/bilan/pieces` (`nom`, `contenu_base64`, `eleves[]`, `aucun_eleve_identifiable`) | porteur, `voyages.valider` ; sortie `rentree` |
| `GET /voyages/{id}/bilan/pieces/{pid}` (fichier) | porteur, `voyages.valider` ; droit à l'image revérifié |
| `POST /voyages/{id}/bilan/pieces/{pid}/retirer` | porteur, `voyages.valider` ; sortie `rentree` |
| `GET /voyages/prestataires/{pid}/tiers` | gestion, `voyages.prestataires`, `voyages.valider` |
| `POST /voyages/prestataires/{pid}/tiers/rattacher` (`fournisseur_id`) | `voyages.argent` ou `fournisseurs.gerer` |
| `POST /voyages/prestataires/{pid}/tiers/creer-fournisseur` | idem + `fournisseurs.gerer` |
| `POST /voyages/prestataires/{pid}/tiers/detacher` | `voyages.argent` ou `fournisseurs.gerer` |
| `GET /voyages/prestataires/{pid}/commandes` | gestion, `voyages.prestataires`, `voyages.valider` |
| `GET /comptabilite/fournisseurs/{id}/commandes-voyages` | lecture des fournisseurs (socle 48) |
| `GET /comptabilite/fournisseurs/{id}/prestataire-voyages` | lecture des fournisseurs (socle 48) |

Les routes de conservation existantes (`voyage_conservation_*`) sont inchangées ; leurs réponses listent deux échéances de plus.

## 5. Compteurs
- Migrations : 3 (7418, 7419, 7420). Tables nouvelles : 3 (`ent_sortie_bilan_piece`, `ent_sortie_bilan_piece_eleve`, `ent_prestataire_fournisseur`), toutes avec RLS ; le compteur de `tests_rls.rs` se calcule sur le registre (3 entrées ajoutées).
- Catégories de conservation : 8 au total, dont 5 purgées ici (`contacts_chauffeur`, `courrier_non_rattache`, `copies_identite`, `autorisations_parentales`, `dossier`).
- Routes : 11. Tests : 4 (`tests_voyages_v13.rs`).
- Fichiers partagés touchés : `ent-db/src/lib.rs` (3 `mod`), `ent-db/src/registre_donnees.rs` (3 lignes), `domain-eleve/src/fusion.rs` (1 règle), `ent-db/src/voyages_journal_repo.rs` (`photo_montrable` en `pub(crate)`), `ent-api/src/lib.rs` et `routes.rs` (1 `mod`, 1 `merge`), `tests_voyages_v0d.rs` et `tests_voyages_v0c.rs` (quelques assistants de test passés en `pub(crate)`).

---

## Écrans web et mobile du second morceau

- **Web** (fiche de sortie, réglages voyages, prestataires, conservation) : premier degré (taux, délais, suivi de l'IEN, note d'organisation, transmission DSDEN, réglages), FIJAIS (suivi, accord, état civil minimal, liste DSDEN en CSV, dérogation motivée ; **l'arrêt du contrôle demande une confirmation qui nomme la conséquence et laisse une trace en ajout seul**, migration 7414), étranger (opposition OST/IST réservée à la direction, pièces vues, AST préparée, nationalité et titre de séjour, dossier préfecture), pièces du bilan, bloc « Fournisseur de la comptabilité » des prestataires, description des purges dans l'écran de conservation. Modèles purs testés (423 tests de modèles).
- **Mobile** (Android et iPhone) : réunion d'information des parents et AST préparée (PDF) sur la page famille d'une sortie ; participants d'un voyage avec état « bloqué » (sans motif) et saisie « pièce d'identité vue » (aucune photo, aucune copie) pour l'encadrant. « Mes signalements » de mesures d'inclusion indique le prénom de l'enfant.
- **Copie d'identité conservée** (réglage décoché par défaut) : relisible par la **direction seule** (`GET /voyages/{id}/participants/{pid}/copie-identite`, bouton sur le dossier du participant), chaque lecture tracée au journal de la sortie (`copie_identite_consultee`, auteur et jour, jamais de nom) ; détruite 31 jours après le séjour.
- **FIJAIS, encadrant interne** : la liste montre aussi les encadrants présumés hors contrôle (« présumé hors contrôle (personnel interne) ») avec un bouton « Ajouter au contrôle FIJAIS » pour la direction.
- **Non couvert** : saisie par le bénévole lui-même (VOY-275), AST côté famille sur le web, pages de la comptabilité pour les fournisseurs liés, liste des pièces déjà vues sur mobile, préfecture et oppositions sur mobile (restent au web).
- Aucun parcours navigateur ni test contre le vrai backend n'a pu être fait depuis l'environnement de développement.
