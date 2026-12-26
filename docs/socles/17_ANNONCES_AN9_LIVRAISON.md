# Socle 17, lot AN9 (première partie) : notes de service aux personnels

Conception : `17_ANNONCES.md` §7, §17 et §21.4 (reprise telle quelle de l'archive `archive/ent-socle-17-18-conception` ;
ses numéros de migration sont périmés, la plage des annonces est 7560 à 7589).

## Implémenté et testé
- Nature « note de service » ouverte ; les publications aux personnels sont des notes de service ou des annonces.
- Destinataires : tout le personnel, ou par profil (enseignants, vie scolaire, administratif, direction, santé, autres).
  Jamais une famille ni un élève ; un auteur limité à ses classes ne peut pas viser le personnel.
- Publiée sous la signature de son auteur (direction, administratif, CPE), sans second regard.
- Prise de connaissance avec échéance, relance des seuls non-signataires.
- Liste nominative et tableur de preuve de diffusion : auteur et direction seulement, export journalisé.
- Web : rédaction, entrée « Informations » au menu des personnels. Mobile : le fil et la prise de connaissance existants
  servent les personnels.
- Preuve : `crates/ent-db/src/tests_publications_an3.rs` (`note_de_service_aux_personnels`), migration `7560`.

## Reste à faire
Viser par mission, équipe ou site ; « publiée pendant votre absence » ; personnels sans compte ; fil interne sans
suivi distinct. Écrans non joués dans un navigateur.
