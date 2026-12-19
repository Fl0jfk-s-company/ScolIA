# Socle 7 — lot D12e : documents d'un élève et mise à disposition

Statut : **implémenté** (clippy, tests natifs ; routes compilées, non éprouvées contre une base dans ce lot) ; pas encore « testé de bout en bout » ni « validé ».

## Ce que le lot apporte
- Deux routes d'`ent-api` (dans `documents_coffre.rs`, aucun nouveau fichier de routes) :
  - `GET /documents/registre?eleve_id&nature_code&etat&limite` : le registre des documents émis, déjà fait en base
    (`registre_for_actor`, `documents.registre.lire`, titre neutre servi hors droit du domaine), maintenant exposé en HTTP ;
  - `GET /documents/{id}/destinataires` : les destinataires possibles d'un document émis (titulaires de l'autorité parentale
    au jour, l'élève, la personne ou l'agent visé) ; mêmes contrôles que la mise à disposition (`documents.emettre`, droit
    du domaine sur le sujet, jamais C4). C'est une aide : `POST …/mises-a-disposition` relit les droits du destinataire
    et refuse ce qui ne convient pas (élève mineur, sensibilité, nature).
- Écran `/web/eleves/:id/documents` : documents émis pour l'élève (état, nature, date, titre masqué signalé), accusés
  d'ouverture, retrait ou remise avec motif (`documents.classer`), mise à disposition à un responsable ou à l'élève
  (`documents.emettre`) ; lien « Documents » sur la fiche pour qui a `documents.emettre`.

## À éprouver (reste à faire)
- Test `ent-db` contre une vraie base pour `destinataires_possibles_for_actor` (lien suspendu, majorité, document sans élève).
- Mise à disposition en lot (toute une classe) et relance des non-ouverts : non faites.
