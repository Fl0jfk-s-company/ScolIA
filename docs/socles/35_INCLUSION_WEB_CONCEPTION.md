# Socle 35 — Inclusion sur le web Leptos (conception, 2026-12-03)

Aujourd'hui le serveur expose une centaine de routes `/inclusion/…` (IN0 à IN12) et les deux applis mobiles en lisent une dizaine ; **le web Leptos n'a aucun module inclusion** (ni types, ni client, ni entrée de navigation, ni droit). Or D-003 réserve au web les tâches complexes : dossiers et signatures, ESS, bilans, examens, liaisons, pilotage. Cette conception définit le module web, en **tranches livrables** (D-021 : conception, contre-revue, puis code).

Niveau : **proposé**. Les faits ci-dessous (routes, gardes) viennent du code d'`ent-api` et d'`ent-db` à la date du jour.

## 1. Faits qui contraignent la conception
- F1 Le serveur contrôle par **rôle et relation**, pas par code du moteur de droits : `in1_gestionnaire` = direction (`accompagnement.gerer`) **ou** référent inclusion en fonction ; coordonnateur UPE2A = agent désigné sur un dispositif ouvert ; AESH = affectation en cours ; lecture des mesures = `amenagements.lire` + relation à l'élève (`staff_eleve`) ; famille = titulaire d'un élève mineur ; élève = lui-même.
- F2 Le web décide l'affichage des entrées de menu avec `DroitsMoteur` (`/roles/mes-droits`). Celui-ci voit la gestion (`accompagnement.gerer`, `peut_gerer_accompagnement`) et la lecture des aménagements (`amenagements.lire`), mais **pas** le référent en fonction, le coordonnateur UPE2A ni l'AESH : un menu bâti sur lui seul cacherait l'inclusion à ces trois profils.
- F2bis **Cohabitation** : le web a déjà `/web/accompagnement` (direction : PAP, PPS, aménagements, générations antérieures), `/web/amenagements` (professeur : « mes élèves aménagés », route `/accompagnement/mes-amenagements`) et `/web/sante-enfant` (famille). Le module inclusion **ne les remplace pas** en W0 à W2 : chemins disjoints (`/web/inclusion…`, le `lien_actif` fonctionne par préfixe), liens croisés depuis l'accueil Inclusion, et convergence décidée plus tard (Q3).
- F6 Dépendances : `?langue=` sur `mes-convocations` (PR 248) et `GET /inclusion/mes-eleves-amenages` (PR 250) ne sont **sur ENT qu'une fois ces PR versées** ; W2 ne démarre qu'après elles. Aujourd'hui **aucun écran ne consomme les modèles traduits** hormis cette jointure : l'écran W1 doit le dire (voir §4).
- F3 Règle R-INC29 : aucun contrôle de rôle codé en dur côté web. L'interface n'est qu'un affichage ; chaque 403 doit être traité.
- F4 Les DTO serveur (`ent-db`) ne dérivent que `Serialize` ; le web vit dans un workspace séparé et partage `ent-types` avec `ent-api`.
- F5 Les réponses `/inclusion/` sont `no-store` et leur rejeu d'idempotence est refusé (409, réponse non conservée). Le web ne doit ni les mettre en cache ni les rejouer.

## 2. Socle web (tranche W0)
### 2.1 Une sonde serveur : `GET /inclusion/mes-acces`
Seule addition serveur de cette conception ; c'est une **règle d'affichage nouvelle**, pas une réutilisation pure des gardes (correction de la contre-revue). Réponse, en **capacités** de l'appelant lui-même :
```
{ "gestion": "droit" | "referent" | null,   // accompagnement.gerer, ou référent en fonction (jamais « un rôle »)
  "coordonnateur_upe2a": bool,              // dispositif UPE2A ouvert, agent non fusionné
  "accompagnant": bool,                     // affectation AESH en cours (EXISTS, sans verrou FOR SHARE)
  "lecture_mesures": bool,                  // pré-filtre : amenagements.lire avec une portée quelconque ; la route juge par élève
  "famille": bool,                          // au moins un élève mineur dont je suis titulaire (EXISTS, une requête)
  "eleve": bool }                           // compte élève lié
```
- Chaque champ ne concerne que l'appelant ; rien de plus n'est appris qu'en essayant les routes. `lecture_mesures` est un **pré-filtre** (la route reste juge, 403 traité).
- Calcul : requêtes `EXISTS` nommées dans `ent-db` (la requête du coordonnateur d'`inclusion_in8d.rs` est factorisée en `pub(crate)` ; l'AESH est réécrite sans verrou ; famille et élève : une requête, pas une par enfant). Réponse `no-store` (couche `sans_cache` des autres routes inclusion). Pas de trace nominative (aucun élève) ; la consultation de la sonde n'est pas journalisée.
- Tests serveur par rôle sur base de labo : direction, référent, référent retiré, coordonnateur (dispositif ouvert puis fermé), agent fusionné, AESH (affectation en cours, future), professeur, famille (titulaire d'un mineur, sans autorité, enfant majeur), élève, compta : seul l'attendu est vrai.
- Pourra servir aux mobiles pour remplacer l'heuristique `Capacites` (hors périmètre).
### 2.2 Types et client
- `ent-types/src/inclusion.rs` : DTO `Deserialize` + `Serialize` des écrans livrés, champs optionnels en `#[serde(default)]` (un champ serveur ajouté ne casse pas le web) ; **un test de parité** dans `ent-api` sérialise le DTO serveur et le désérialise en DTO web. Les listes fermées (les 5 documents) sont comparées à `ent_db::inclusion_in8d::DOCUMENTS` par un test de `ent-web-server` (précédent : `listes_fermees_alignees_sur_le_serveur`).
- `ent-web-api/src/inclusion.rs` : méthodes `ApiClient` typées, une par route, erreurs `ApiError` (le 403/404 sont des états d'écran, pas des pannes).
### 2.3 Navigation et accès
- Un contexte `AccesInclusion` (signal) vit dans `noyau/` (un module n'en dépend pas d'un autre), à côté de `DroitsMoteur`, qui reste la source des droits du moteur ; il est chargé après la connexion **et rafraîchi à l'entrée de `/web/inclusion`** (un référent peut être désigné en cours de session) ; vidé à la déconnexion. **Échec de la sonde = aucune entrée de menu** (jamais « tout afficher »), et l'accueil Inclusion affiche « Impossible de vérifier vos accès » avec « Réessayer ».
- Entrée de menu **« Inclusion »** (`/web/inclusion`) si l'un des champs est vrai : **la sonde est l'unique source** (pas de `droits.portail_famille` en parallèle, qui contredirait `famille`). Tests de menu pour chaque profil existant, parent et élève compris (`navigation.rs`).
- Page d'accueil `/web/inclusion` : cartes selon `AccesInclusion` (gestion, UPE2A, accompagnant, mes élèves, mes aménagements) et liens vers `/web/accompagnement`, `/web/amenagements`, `/web/sante-enfant`. Une carte absente = route inaccessible, mais l'URL directe affiche l'état « accès refusé » du serveur (403), jamais une page blanche.
### 2.4 Conventions (FRONTEND_LEPTOS.md)
Un module `modules/inclusion/` à sous-modules par écran ; chacun : `modele.rs` (logique pure testée en natif) + vues. Aucune dépendance entre modules. Libellés français, composants `ent-web-ui` seuls. Aucune donnée d'élève hors des écrans dédiés ; aucun stockage navigateur.

## 3. Écrans par acteur (cible) et tranches
| Tranche | Acteur | Écrans | Routes |
|---|---|---|---|
| **W0** | tous | socle §2 + accueil Inclusion | `mes-acces` |
| **W1** | direction, référent | **Modèles de documents traduits** (liste par document et langue, création d'une version, aperçu) ; **Paramètres** ; **Référents** | `modeles-traduits`, `parametres`, `referents` |
| **W2** | professeur, AESH, élève, famille | « Mes élèves à aménagement » (PR 250 ; non lus d'abord, accusé de lecture à l'ouverture avec confirmation ; lien croisé avec `/web/amenagements`) ; « Mes accompagnés » + notes ; « Mes aménagements » (+ avis de l'élève ; `?eleve=` obligatoire : l'élève passe son identifiant, la famille choisit d'abord l'enfant avec le composant `choix_enfant` existant) ; « Mes convocations » avec le modèle traduit choisi par `?langue=` (PR 248) | `mes-eleves-amenages`, `mesures/lecture`, `mes-accompagnes`, `mes-mesures`, `mesures/retour`, `mes-convocations` |
| W3 | gestion | Dossiers et versions : ouverture, rédaction, soumission, **signatures** (empreinte), reconduction, clôture ; besoins signalés ; accès et journal | `dossiers…`, `versions…`, `besoins…`, `journal` |
| W4 | gestion, professeurs | Réunions (ESS) : planifier, convoquer, tenir, comptes rendus, diffusion, bilans demandés/rédigés | `reunions…`, `mes-bilans-a-rediger`, `avis-a-rendre` |
| W5 | gestion, secrétariat | Examens (sessions, demandes, décisions), liaisons inter-établissements, tutorat, dispositifs collectifs et UPE2A, pilotage (conformité, cycle, statistiques) | `examens…`, `liaisons…`, `tutorats…`, `collectifs…`, `pilotage…` |
Chaque tranche est une PR (ou deux) indépendante, derrière W0.

## 4. Détail de W1 (écran des modèles traduits)
- **Entrée** : `gestion != null` ou `coordonnateur_upe2a`. Création : direction ou référent seulement (le coordonnateur reçoit 403 ; l'écran masque le formulaire pour lui mais traite le 403).
- **Honnêteté de l'écran** : bandeau « Ces modèles ne sont utilisés pour l'instant que dans la convocation aux réunions, pour la famille et l'élève qui demandent cette langue. Les autres documents partent dans la langue de l'établissement. »
- **Liste** : on charge **une fois** (200 lignes au plus, dernière version de chaque couple document × langue ; il n'existe pas d'historique des versions) ; **filtres locaux** document et langue dans `modele.rs` (un GET écrit une ligne d'audit : pas de requête par changement de filtre, pas de rafraîchissement automatique). Tableau document × langue avec `<th scope>`, légende, cellule vide = « aucun modèle ». Chaque texte porte `lang="{code}"` et `dir="rtl"` pour ar, fa, he, ur, ps, ku, sd (sinon `dir="auto"`).
- **Création**, contrôle local pur aligné **exactement** sur le serveur : document dans la liste fermée de 5 ; langue = 2 ou 3 lettres ASCII minuscules, **sans** trim ni mise en minuscules (`FR` et ` fr` sont refusés) et format seulement (pas d'appartenance à l'ISO 639) ; texte : trim, puis 1 à 8000 **points de code** (pas d'unités UTF-16, pas de `maxlength` HTML seul), compteur affiché, texte trimmé envoyé. Un texte vide affiche « Le texte est vide » (le message serveur « 8000 caractères au plus » serait trompeur). Rappels à la saisie : texte générique **sans donnée d'élève** (non contrôlé par le serveur) ; **inaltérable** une fois validé (ajout seul : une donnée saisie par erreur ne se retire pas par l'interface) ; seul le texte français fait foi ; aucune traduction automatique.
- **Envoi** : confirmation (« ce texte sera validé et ne pourra plus être modifié ; une correction crée une version »), bouton désactivé pendant l'envoi (une écriture à la fois), « version N créée » au 201. **Après une erreur réseau ou un délai dépassé, recharger la liste avant de proposer de réessayer** (la version a pu être créée). Le web n'envoie pas d'`Idempotency-Key` : deux envois = deux versions, d'où ces garde-fous.
- **Erreurs réelles** : 403 (« Vous n'avez pas accès »), 422 (texte du serveur rattaché au champ concerné, `aria-describedby`, `aria-invalid`), 5xx et réseau (réessayer), session perdue (reconnexion). Pas de 404 ni de 409.
- **Rendu** : texte échappé, `white-space: pre-wrap`, jamais de HTML (`inner_html` interdit). Dialogue de confirmation : titre statique, focus rendu au bouton d'origine, résultat annoncé en `aria-live`, longue prévisualisation sans piège de focus.
- **Paramètres** (lecture `in1_gestionnaire`) et **Référents** (désignation et retrait : à vérifier avant de dessiner les boutons, probablement direction seule via `in1_direction`) : détaillés avant leur code, dans la même PR de conception.

## 5. Détail de W2 (écrans quotidiens sur le web)
Mêmes règles que sur mobile (IN10a, IN8b suite) : l'ouverture des mesures d'un élève par un professeur **vaut accusé de lecture** et est confirmée ; la famille ne voit jamais l'avis de l'élève et n'a pas les touches d'avis ; le modèle traduit n'est joint qu'à la famille et à l'élève ; pas de rafraîchissement automatique des écrans qui tracent à chaque appel. Le web ne réécrit aucune règle : il affiche ce que le serveur rend.

## 6. Sécurité, accessibilité, tests
- **Sécurité** : pas de clé ni de logique d'autorisation côté client ; pas de cache navigateur des réponses `/inclusion/` ; aucun identifiant d'élève dans l'URL des écrans de liste (seulement sur les écrans de détail, comme le reste du web) ; en-têtes `no-store` conservés ; la déconnexion vide l'état du contexte `AccesInclusion`.
- **Accessibilité** : composants `ent-web-ui` (étiquettes, focus, contrastes) ; formulaires étiquetés, erreurs liées au champ ; tableau avec en-têtes de colonnes ; confirmation en dialogue accessible.
- **Tests** (FRONTEND_LEPTOS.md §9) : un test **contre le vrai backend** (`ent-web-server/tests/`, base labo : rendu, parcours principal, erreurs API, **un rôle refusé**) et un parcours navigateur (clavier, 375 px, axe-core) quand l'outillage le permet ; logique pure en natif (bornes, filtres, libellés, tri non lus d'abord) ; parité JSON serveur/web ; test serveur de `mes-acces` par rôle (direction, référent, coordonnateur UPE2A, AESH, professeur, famille, élève, compta : seul l'attendu est vrai) ; test web : le menu n'affiche « Inclusion » que si `mes-acces` le permet, et échec de la sonde = aucune entrée.

## 7. Risques et questions
- R1 **Aucune vérification locale du web** (pas de cible wasm ni de navigateur dans cet environnement) : on s'appuie sur `cargo check` natif des crates web et sur la CI (clippy, tests, build wasm). Annoncé comme tel.
- R2 `mes-acces` suppose une lecture par rôle ; un rôle paramétrable (moteur) pourrait donner `amenagements.lire` : couvert par `lecture_mesures` calculé avec `a_action_quelconque`, comme `inclusion_mes_eleves_amenages_for_actor`.
- R3 Volume : W3 à W5 sont de gros lots (dossiers signés, ESS, examens) ; chacun mérite sa propre conception détaillée avant code. Seules W0 à W2 sont figées ici.
- Q3 Convergence avec `/web/accompagnement`, `/web/amenagements` et `/web/sante-enfant` : à trancher avant W3 (qui remplace quoi).
- Q1 (direction, pilote) Qui lit les modèles traduits : coordonnateur UPE2A en lecture seule (comportement serveur actuel) ; faut-il aussi l'enseignant d'accueil ? Le web suit le serveur.
- Q2 (direction) Le **retour de l'élève** sur ses mesures (porté sur mobile et à porter sur le web en W2) supposait, selon la conception IN10a, une décision sur l'âge et l'accord des responsables : le serveur le limite à l'élève lui-même ; la décision reste à confirmer au pilote.

## 8. Niveau et suite
Conception : proposé. W0 à W2 : à implémenter et tester (natif + CI), non validés dans un navigateur. W3 à W5 : à concevoir.

## Livraison W0 (2026-12-04)
- Serveur : `GET /inclusion/mes-acces` (versé, PR 257). Web : `ent-types::inclusion::MesAccesInclusionDto`, `ent-web-api::inclusion`, `noyau/acces_inclusion.rs` (source unique de l'entrée de menu), `navigation::avec_inclusion`, page `/web/inclusion` (redemande la sonde à chaque ouverture, « Réessayer » en cas d'échec), tests natifs (7).
- Écart assumé par rapport à la conception : la sonde est aussi lue **une fois au chargement de la coquille** pour poser l'entrée de menu (une requête de plus après l'identité) ; la page, elle, la relit à chaque ouverture.
- Non vérifié ici : rendu navigateur (pas de wasm ni de navigateur en local), parcours clavier et lecteur d'écran ; compilation SSR et tests natifs seulement.

## Livraison W1a (2026-12-04) : modèles de documents traduits
- Écran `/web/inclusion/modeles-traduits` (lien depuis l'accueil pour la gestion et le coordonnateur UPE2A) : bandeau d'honnêteté, liste chargée une fois (filtres locaux), tableau avec `<th scope>`, texte échappé en `pre-wrap` avec `lang` et `dir`, formulaire de création pour direction et référent seulement, confirmation avant envoi, rechargement de la liste après erreur réseau ou 5xx (avertissement « la version a peut-être été créée »).
- Contrôles purs alignés sur le serveur (`modeles_modele.rs`) : langue 2 à 3 lettres ASCII minuscules sans trim, texte trimmé de 1 à 8000 points de code ; parité de la liste des documents et de la borne vérifiée par `in8d_parite_documents_et_borne_avec_ent_types` (ent-db).
- Non vérifié ici : rendu navigateur, clavier, lecteur d'écran, 375 px ; test contre le vrai backend (`ent-web-server/tests/`) non écrit dans cette PR.

## Livraison W1b-1 (2026-12-05) : réglages de l'inclusion
- Écran `/web/inclusion/parametres` (lien depuis l'accueil pour la gestion) : mode du document (direction seule ; le référent le voit, le serveur refuse son changement), rappel (1 à 365 jours), délai de convocation (0 à 90), organisation des AESH (type + nom facultatif d'une ligne de 120 caractères au plus). Lecture chargée une fois (tracée) ; bouton « Relire les réglages » après un conflit (409 : réglages modifiés ailleurs) ; confirmation avant de changer le mode ; `version` 0 = défauts, dit à l'écran.
- Contrôles purs alignés sur le serveur (`parametres_modele.rs`, 6 tests natifs).
- Reste de W1b : **référents** (désignation et retrait : direction seule via `in1_direction`, sélecteur d'agent à brancher sur l'annuaire du personnel, un référent ne se désigne pas lui-même).
- Non vérifié ici : rendu navigateur, clavier, lecteur d'écran ; pas de test contre le vrai backend.

## Livraison W2a (2026-12-10) : mes élèves à aménagement et mes accompagnés
- Écrans web, sans route serveur ajoutée : `/web/inclusion/mes-eleves` (`GET /inclusion/mes-eleves-amenages`, non lus d'abord, filtre local par nom ou classe et « non lus seulement », « Prendre connaissance » / « Relire » avec confirmation avant `POST /inclusion/mesures/lecture`, liste relue une fois après l'accusé) et `/web/inclusion/mes-accompagnes` (`GET /inclusion/mes-accompagnes` : type, plages de la semaine, mesures du catalogue ; notes chargées **à la demande** puis ajout d'une note de 600 caractères au plus, rechargement après une erreur réseau avant tout nouvel essai).
- Accueil `/web/inclusion` : les deux liens apparaissent selon `lecture_mesures` et `accompagnant` (la sonde reste l'unique source). Aucun rafraîchissement automatique : chaque lecture est tracée par le serveur.
- Types `ent-types::inclusion` (`EleveAmenageDto`, `MonAccompagneDto`, `PlageDto`, `NoteAccompagnementDto`…), client `ent-web-api::inclusion`, test de parité serveur/web sans base (`tests_inclusion_w2_parite`, dont la borne de 600 caractères), 15 tests natifs de logique d'écran.
- Reste de W2 (tranche W2b) : « Mes aménagements » avec l'avis de l'élève et « Mes convocations » avec le modèle traduit.
- Non vérifié ici : rendu navigateur, clavier, lecteur d'écran, 375 px ; test contre le vrai backend (`ent-web-server/tests/`) non écrit dans cette PR.

## Livraison W2b (2026-12-10) : mes aménagements et mes convocations
- `/web/inclusion/mes-amenagements` : l'élève (identifiant d'élève donné par la session) voit ses mesures expliquées, son dernier avis, et donne un avis (« m'aide », « me gêne », « je ne sais pas ») ; la famille choisit d'abord l'enfant (composant `choix_enfant`), voit les mêmes mesures **sans** l'avis de l'élève ni boutons d'avis (le serveur ne rend pas l'avis au titulaire). Après une erreur réseau ou 5xx, les mesures sont relues avant tout nouvel avis.
- `/web/inclusion/mes-convocations` : nature, élève, jour, heure, lieu, statut, qualité, relevé codé des décisions une fois la réunion diffusée ; pour la famille et l'élève, champ « langue » (2 ou 3 lettres minuscules, contrôlé comme le serveur), bouton « Afficher dans cette langue » (la liste n'est relue que sur ce bouton), texte traduit montré seulement s'il porte la langue demandée, avec « Traduction indicative : seul le texte français fait foi ».
- Accueil : ces deux liens pour `famille` ou `eleve` (sonde). Parité serveur/web étendue (`MaMesure`, `MaConvocation`, liste des avis). Aucune route serveur ajoutée ; seule `AVIS` passe en `pub(crate)` pour le test.
- Non vérifié ici : rendu navigateur, clavier, lecteur d'écran, 375 px ; test contre le vrai backend non écrit.
