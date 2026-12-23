# Socle 3 (inscriptions) — réinscription des familles sur mobile (Android et iOS)

Niveau : **implémenté**, cœurs Kotlin et Swift avec tests (le noyau Kotlin est rejoué ici ; Swift et les écrans Compose / SwiftUI ne sont pas compilés dans le conteneur de rédaction : CI Android et iOS). Rien validé sur appareil.

## Ce que le responsable fait depuis son téléphone
- **Voir la réinscription de chaque enfant** (`GET /inscriptions/famille/reinscriptions`) : campagne, état en clair (« À confirmer », « Confirmée, en cours d'examen », « Réinscription validée », « Départ annoncé »), référence, échéance, message de fermeture du secrétariat, motif d'une décision, pièces encore attendues (refus et motif dits).
- **Confirmer** (`POST …/{id}/confirmer`) : régime au choix (garder l'actuel, externe, demi-pensionnaire, interne), après confirmation. Sans régime, le corps est `{}` : le serveur garde l'actuel.
- **Annoncer un départ** (`POST …/{id}/depart`) : motif obligatoire (1000 caractères), date facultative `jj/mm/aaaa` (une date impossible est refusée avant l'envoi), après confirmation.
- Les gestes proposés sont ceux du champ `actions` du serveur (`confirmer`, `annoncer_depart`) : aucune règle d'état n'est recopiée côté applis.

## Sécurité
Module affiché à la famille ; le serveur juge (autorité parentale, campagne ouverte, état du dossier). Clé d'idempotence par intention. Aucune donnée gardée hors ligne ; iOS masque l'écran en capture. Les pièces, la banque, le mandat et la préinscription publique (jeton, sans compte) restent sur le web.

## Contrat
`contrat/mobile/routes.d/reinscription.txt` ; fixtures `contrat/mobile/reinscription/` produites par `tests_contrat_mobile` (`ent-types/src/inscriptions.rs`, `ENT_ECRIRE_FIXTURES=1` les réécrit) ; le même test vérifie que les corps envoyés par les applis se lisent avec `ConfirmationReinscriptionBody` et `DepartBody`. Ordre d'affichage 193.
