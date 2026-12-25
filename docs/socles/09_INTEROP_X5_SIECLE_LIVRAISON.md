# Socle 9 — lot X5 (première part) : import des exports SIECLE BEE

- **Date :** 2026-12-19. **Conception :** `09_INTEROP.md` FX-02, §25 (lot X5).
- **Statut :** codé, testé en unitaire (8 tests du lecteur, 38 pour `ent-echanges`) et en HTTP (test ajouté à `tests_inscriptions.rs`, **non exécuté localement : pas de base**, la CI est le premier passage). Connecteur **`Experimental`** : lecteur écrit **sans fichier réel** (D-14), schéma tolérant, à valider sur trois établissements avant `Disponible`.
- **Existant constaté avant de coder :** moteur d'import d'élèves (migration 144, `ent-db/src/imports.rs`) avec aperçu, rejets ligne à ligne et jamais d'écrasement, mais lisant seulement le CSV maison `scolia_eleves_v1` et **sans écran web** ; `ent-echanges` (garde-fous, rapprochement, mémoire de la source) non branché. Aucun lecteur SIECLE, STS-web, ONDE (spécification sur Pléiade, bloqué) ni logiciel d'emploi du temps (hors EDT CSV 060).

## Ce que fait le lot
`POST /imports/siecle` (droit `imports.appliquer`) : `ElevesSansAdresses.xml` (ou `ElevesAvecAdresses.xml`) + `ResponsablesAvecAdresses.xml` facultatif, envoyés en base64 (l'encodage d'origine, souvent ISO-8859-1, est conservé et décodé côté serveur).
1. **Garde-fous d'identité du fichier (R-X5/R-X6)** : UAI du fichier comparée à celle des sites de l'établissement (étrangère → refus, rien conservé ; illisible → refus ; UAI de l'établissement non renseignée → note) ; année différente de l'année courante → **refus** (le lot ne porte pas d'année et le moteur affecte aux classes courantes ; préparer une rentrée demandera que le lot porte l'année visée).
2. **Lecture** (`ent-echanges::siecle`, logique pure) : élèves (INE, état civil, sexe, division par `STRUCTURES_ELEVE` type D ou balise), élèves sortis ignorés, doublons d'`ELEVE_ID` ignorés, responsables (légal 1 puis 2, deux repris, le surplus signalé), liens orphelins signalés.
3. **Rapport** sans donnée personnelle (seul l'`ELEVE_ID` interne est cité) : comptes, avertissements (200 détaillés, total exact), notes d'hypothèses.
4. **Aperçu** par le moteur existant (lot `a_creer` / `existant` / `rejet`, motifs par ligne). Rien n'est écrit tant que `POST /imports/{id}/appliquer` n'est pas appelé ; un élève existant n'est jamais modifié.

## Sécurité
`roxmltree` : DTD refusée (pas d'entité externe ni d'expansion), 2 millions de nœuds au plus ; avant l'analyse (récursive), un balayage linéaire refuse plus de 64 niveaux ou 64 attributs par balise (`xml_sur`) ; lecture hors des fils du serveur ; corps 17 Mio, 6 Mo par fichier décodé. NUMEN et adresses jamais lus (testé). Droit contrôlé avant tout traitement. Nouvelle dépendance : `roxmltree` 0.20 (MIT/Apache-2.0, sans dépendance).

## Hypothèses et limites (à lever sur fichiers réels)
- Balises : celles citées par `02_ELEVE.md` (§2.4) ; le reste reprend les noms d'exports connus [H]. Une valeur non reconnue est signalée, jamais inventée.
- **Régime non repris** (table de codes SIECLE non confirmée). **Codes de parenté** 10 père, 20 mère, 30 tuteur, autres « autre » : hypothèse annoncée dans le rapport avec la répartition obtenue.
- Pas de lecture directe du `.zip` (décompresser avant dépôt) ; `Structures.xml` et `Nomenclature.xml` non lus (la division suffit au rapprochement avec les classes existantes).
- Ne passe pas par les commandes du socle 2 : le moteur 144 écrit toujours directement (écart déjà consigné au lot X0, remplacé au lot X2c).

## Reste à faire
1. (Fait) Écran web `/web/imports/siecle` : voir ci-dessous.
2. STS-web (`sts_emp`, lot X6) : mêmes méthodes, cibles socles 5 et 6 ; ONDE et logiciels d'EDT : bloqués par la spécification / les fichiers réels.
3. Jeux d'or anonymisés réels, puis recette sur trois établissements.

## Écran web (`ent-web-app/src/modules/import_siecle.rs`)
Page `/web/imports/siecle`, entrée de menu « Importer SIECLE » selon le droit `imports.appliquer` (le serveur reste juge). Dépôt de deux fichiers XML (octets envoyés en base64, encodage conservé), puis **rapport** (comptes, répartition des liens de parenté à vérifier, notes, avertissements) et **aperçu** (à créer / déjà présents / rejetés ; rejets détaillés d'abord, 100 lignes au plus). Validation par une case de confirmation puis `POST /imports/{id}/appliquer` ; un nouveau dépôt remplace l'aperçu. Modèle d'écran pur testé en natif (4 tests). Vérifié : compilation SSR et wasm, clippy `-D warnings`, 1231 tests du crate. **Non vérifié** : parcours navigateur (axe, 375 px), test contre le backend (pas de base ici).

## Correctif PA-10 (2026-12-22) : responsable légal
La première version lisait `RESP_LEGAL` puis le perdait : chaque responsable recevait l'autorité parentale et les droits. Désormais :
- `RESP_LEGAL` 1 ou 2 : responsable légal. 0 : non légal. **Absent, vide, inconnu ou contradictoire : non légal**, signalé au rapport avec le nom de l'élève et du responsable (`responsable_legal_a_verifier`).
- La valeur passe au moteur par les colonnes `resp1_legal` / `resp2_legal` (migration 3915).
- Un non légal est créé **sans autorité parentale, sans accès aux notes, à la vie scolaire ni aux justificatifs, non payeur, dans un foyer distinct**. Son lien avec l'élève reste enregistré (personne à connaître, sans droits). Le rapport le compte.
- **CSV sans la colonne** (`POST /imports/eleves`) : aucun droit par défaut, avertissement dans l'aperçu (`avertissements`, lignes marquées « à vérifier »). `tous_responsables_legaux: true` les déclare tous légaux. Le choix est conservé sur le lot (`ent_import_lot.responsables_legaux`, avec auteur et date) et repris dans l'événement d'application. Ce format n'a pas encore d'écran web : le choix se fait par l'API.
- Deux responsables au même e-mail mais de noms différents restent deux personnes (aucune ne reçoit les droits de l'autre).

**Reste une règle à fixer avec l'établissement** : ce que voit une personne liée mais non légale si un compte lui est ouvert plus tard (contact d'urgence, personne autorisée à récupérer l'enfant).

