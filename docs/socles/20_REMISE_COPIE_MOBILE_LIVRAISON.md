# Socle 20 (cahier de textes, lot C5) — « Mes rendus » sur mobile (Android et iOS)

Niveau : **implémenté**, cœurs Kotlin et Swift avec tests (le noyau Kotlin est rejoué ici ; Swift et les écrans Compose / SwiftUI ne sont pas compilés dans le conteneur de rédaction : CI Android et iOS). Rien validé sur appareil.

## Ce que l'élève fait depuis son téléphone
- **Mes travaux à rendre en ligne** : lus dans son agenda (`GET /cahier/c3/agenda`, de 14 jours avant à 28 jours après aujourd'hui), seuls les travaux à rendu « en ligne » sont gardés, par échéance.
- **Un travail** (`GET /cahier/c5/travaux/{id}/remise`) : échéance (délai accordé dit sans motif), état, accusés de réception, retour du professeur (note seulement si le professeur l'a choisie ; un statut n'est jamais converti en « 0 / 20 »), demande de délai.
- **Brouillon** (`PUT …/brouillon`) puis **dépôt** (`POST …/depot`) : le dépôt est horodaté côté serveur, numéroté et irréversible, donc **toujours après confirmation** ; l'accusé (« Dépôt n° 1 reçu le … à … ») est affiché. Le texte est obligatoire pour un dépôt (20 000 caractères), le commentaire facultatif (2 000).
- **Demander un délai** (`POST …/delai`, 1000 caractères, facultatif), possible tant qu'aucune demande n'est ouverte.

## Sécurité
Module réservé à l'élève : la famille ne lit jamais les dépôts (R-C37). Le serveur juge (clôture, retard accepté, droit de déposer, `raison_fermeture` affichée telle quelle). Clé d'idempotence par intention : une coupure ne donne pas un double dépôt. Aucune donnée gardée hors ligne ; iOS masque l'écran en capture.

## Reste sur le web
**Fichiers et photos de copie** (dépôt multipart : un sélecteur de fichier et l'appareil photo sont à concevoir avec les plafonds du socle 7), travail en groupe, « je n'arrive pas à déposer », retrait de pièce, lien court vers une pièce du retour. Ce choix est dit à l'écran.

## Contrat
`contrat/mobile/routes.d/remise_copie.txt` ; fixtures `contrat/mobile/remise_copie/` produites par `tests_contrat_mobile` (`ent-types/src/cahier_c5.rs`, `ENT_ECRIRE_FIXTURES=1` les réécrit) ; le même test vérifie que les corps envoyés se lisent avec `DepotBody` et `DemandeDelaiBody`. Ordre d'affichage 194.
