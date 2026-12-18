# Socle 7 — lot D12c : écran web « Mes documents » (coffre)

Statut : **implémenté et testé** (tests natifs, rendu serveur) ; pas encore « validé » en usage réel.

## Ce que le lot apporte
- Écran `/web/mes-documents` pour les familles, élèves et agents : liste du coffre (titre, numéro, nature lisible,
  date de mise à disposition, version), état « Jamais ouvert » / « Ouvert le … », ouverture du PDF (lien vers
  `/documents/coffre/{id}/fichier` par le relais, nouvel onglet) et export ZIP avec les mêmes filtres.
- Filtres : enfant (famille), type de document (inscriptions, dossier de l'élève), année, « mes documents personnels ».
  Le serveur reste juge : lien avec autorité parentale relu au jour, sensibilité, parents séparés, document annulé ou
  remplacé. Un document « confidentiel » (C3) est signalé.
- Suivi pour le personnel qui lit le registre (`documents.registre.lire`) : documents jamais ouverts par type, accusés
  d'ouverture par document (parent, élève, agent), accusé attendu signalé.
- Retrait et remise à disposition pour `documents.classer` : motif obligatoire (3 à 500 caractères), avertissement si le
  titulaire avait déjà ouvert le document.

## Fichiers
- Client : `ent-web-api/src/documents_coffre.rs` (`coffre_liste`, `coffre_accuses`, `coffre_non_ouverts`,
  `coffre_retirer`, `coffre_rendre`, liens fichier et export).
- Écran : `ent-web-app/src/modules/coffre_documents/{mod.rs,modele.rs}` ; menu « Mes documents » (famille, élève,
  personnel) ; aucune feuille de style nouvelle (composants existants).
- Tests : natifs dans `modele.rs` et `documents_coffre.rs`, rendu dans `ent-web-server/tests/coffre_documents.rs`.

## Reste à faire (hors lot)
- Mettre un document à disposition depuis l'écran (route `POST /documents/{id}/mises-a-disposition` déjà livrée) : à
  brancher sur la fiche d'élève et sur les écrans émetteurs (inscriptions, certificats), qui connaissent le document.
- Libellés des natures : table courte de natures connues ; les autres sont lues dans leur code.
- Application mobile : écran équivalent (liste + ouverture), non fait.
