# Socle 49 — lots RH16 et RH16b : mes bulletins (livraison)

## Livré
- **RH16** : `GET /rh/moi/bulletins` (liste), `GET /rh/moi/bulletins/{id}` (détail, journalisé en ajout seul dans `ent_paie_bulletin_lecture`, migration 3060). Seuls les bulletins d'un calcul `valide` du salarié de la session sortent. Android (`PaieBulletins.kt`, `MesBulletins.kt`) et iOS (`PaieBulletins.swift`, `MesBulletins.swift`).
- **RH16b** : `GET /rh/moi/bulletins/{id}/pdf` — bulletin en PDF produit à la demande (moteur `ent-pdf`, déterministe), même droit et même journal que le détail, `no-store`, pièce jointe.

## Non livré, et pourquoi
- **Dépôt au coffre de documents** : l'émission du socle 7 (`emettre_document_for_actor`, coffre agent « Mes documents » déjà lu par `documents_coffre`) exige un cachet d'établissement et un moteur de rendu composés par l'API. Aucun cachet n'existe en production (seulement `CachetIndisponible` et les cachets de test) et aucune route n'émet de document. Dès qu'ils existent : déclarer la nature `paie.bulletin` (domaine RH, sensibilité C3, exemplaire d'agent au coffre) et reprendre `rendre_bulletin_pdf`.
- Le PDF n'est pas scellé et reste un bulletin simplifié : les mentions légales de l'employeur (SIRET, convention, congés, cumuls) ne sont pas encore portées par le calcul.
- Mobile : ouverture du PDF depuis l'appli (téléchargement avec jeton Bearer) à brancher dans une suite.
