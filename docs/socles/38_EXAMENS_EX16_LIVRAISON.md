# Socle 38 — Examens, lot EX16 : centre d'examen, IA, mobile surveillant, tableau de bord, traçabilité

Statut : **implémenté, testé en local (serveur : registre, migrations, unités ; web : tests purs ; Android : tests du cœur)**. Les tests de base de données (`tests_examens_ex16.rs`, feature `labo`), Compose et SwiftUI ne sont jugés que par la CI. Pas « prêt pilote ».

## Ce que le lot livre

| Exigence | Livré |
|---|---|
| EXA-400 à 406 : centre d'examen (établissement centre d'une session nationale ou de certification) | Migration `2775_examens_ex16_centre.sql`, `ent-db/src/examens_ex16.rs`, routes `/examens/centre/...`. Liste des candidats et des surveillants reçue du rectorat (ajout seul, suppression possible seulement après la fin de la session), réception des sujets (2 témoins distincts, une seule réception par épreuve), ouverture (observation obligatoire si les scellés ne sont pas intacts, ordre de la chaîne imposé par déclencheur), bordereau de remise (après l'ouverture), purge après la session avec rapport conservé. Suivi par épreuve : étape `a_recevoir`, `a_ouvrir`, `a_remettre`, `terminee`. |
| EXA-410 à 413 : IA | Capacités et tâches typées déclarées dans `ent-ia` (`registre.rs`, `tache.rs`), validées par `valider` et `valider_taches`. Les propositions (placement, surveillances, oraux, brouillon d'information) sont des commandes **simulées**, confirmées (N2), à validation humaine ; le contrôle de plan est une lecture ; l'explication d'une mesure au surveillant est déterministe (sans modèle). |
| EXA-420 à 422 : mobile | Module « Surveillance d'examen » (Android et iOS, ordre 234) : mes surveillances, appel de la salle, émargement, sortie (copie rendue ou abandon), incident. Le module convocation élève et famille existait déjà (lot mobile Examens). |
| EXA-430, 431 : tableau de bord et indicateurs | `GET /examens/tableau-de-bord` : par session, candidats, épreuves, salles, surveillants, incidents ouverts, état « prête » et codes de problèmes. Page web `/web/examens/tableau-de-bord`. |
| EXA-482 : registre des traitements | `GET /examens/registre-traitements` (droit conformité, direction) : tables `ent_exa_*` du registre des données. |
| EXA-483 : données d'un élève | `GET /examens/eleves/{id}/donnees` : décompte par rubrique, jamais le contenu. |
| EXA-484 : purge | Rapport de purge conservé, `GET /examens/purges`. |
| EXA-485 : journal de lecture des aménagements | Chaque lecture d'une décision d'aménagement ajoute une ligne à `ent_exa_amenagement_lecture` (ajout seul) ; `GET /examens/eleves/{id}/amenagements/lectures` (droit conformité). |

## Interdits de l'IA (§16, R-EX14, R-EX27, RG-X28)

Aucune capacité ne lit un sujet avant l'heure, ne corrige, ne note, ne propose une note, ne décide ni ne suggère un aménagement, ne qualifie une fraude, ni ne lit une décision au-delà des mesures. Aucune donnée de santé (sensibilité C3 absente). Les capacités de proposition sont toutes de la sensibilité C1 ; l'explication d'une mesure est C2 et locale.

## Sécurité

Cloisonnement par établissement (RLS, clés composites), droits côté serveur (`examens.session_gerer` pour le centre ; `conformite.lire` pour le registre, la purge et le journal de lecture), tables de la chaîne en ajout seul (déclencheur et TRUNCATE refusés), registre des données à jour. Le surveillant ne reçoit que les codes de mesures, jamais le motif.

## Ce que ce lot ne fait pas (honnêtement)

- **Pas d'émargement hors ligne** (EXA-421 en partie) : une coupure empêche l'action et le dit ; aucune file locale.
- **EXA-422 (erratum reçu en salle)** : non fait, aucune route serveur n'existe.
- **EXA-487** : sans objet (aucun lien public).
- **EXA-486** relève d'EX7.
- **Indicateur « réussite »** du tableau de bord : dépend d'EX13 (PR 531, non versée).
- Web : le choix des témoins passe par `/personnel/search` ; aucune entrée de menu n'est ajoutée (accès par URL, comme d'autres pages récentes).
- Les capacités IA sont déclarées (registre, tâches, garde-fous testés) ; leur exécution par le moteur d'orchestration relève des lots IA du socle 30.
- Le champ additif `salle_epreuve_id` est ajouté à `MaSurveillance` (réponse de `/examens/mes-surveillances`) pour que le mobile appelle l'appel de la salle.
