# Socle 12 (assiduité) — vie scolaire du jour sur mobile (Android et iOS)

Niveau : **implémenté**, cœurs Kotlin et Swift avec tests ; écrans Compose et SwiftUI non compilés dans le conteneur de rédaction (CI Android et iOS). Rien validé sur appareil.

## Ce que la vie scolaire fait depuis son téléphone
- **File du matin** (`GET /assiduite/file-du-matin`) : l'ordre est celui du serveur (`rang`) ; filtre par catégorie (urgences, exclus non arrivés, absents après présence, famille non jointe, sans nouvelles, appels non faits, incohérences). Aucun motif d'absence n'est affiché.
- **Je prends** (`POST /assiduite/alertes/{id}/prendre`, verrou de 15 minutes) : proposé seulement si une alerte existe et qu'aucun collègue ne la tient ; le serveur reste juge.
- **Clôturer une alerte** (`POST /assiduite/alertes/{id}/traiter`) : six issues (localisé, arrivé, famille jointe, famille déjà informée, sans suite, fausse alerte ; « corrigé » est réservé au système), après confirmation.
- **Prévenir la famille maintenant** (`POST /assiduite/eleves/{id}/prevenir-maintenant`) : cinq raisons fermées, après confirmation (un avis part) ; le message de retour distingue « déjà fait aujourd'hui », « aucun responsable joignable » et le nombre de destinataires.
- **Exclus de cours** (`GET /assiduite/exclus-du-jour`) : élèves exclus dont l'arrivée n'est pas confirmée, urgents signalés.

## Sécurité et robustesse
- Aucune lecture ne passe par le cache hors ligne (localisation de mineurs, vigilance).
- Écritures : clé d'idempotence par intention ; après une coupure, le message invite à actualiser puis à renvoyer (même clé, aucun doublon).
- Aucun droit n'est déduit côté appli : l'écran existait déjà pour `absences.lire` établissement, `appel.verifier`, `absences.justifier`, `assiduite.signaler`.

## Contrat
`contrat/mobile/routes.txt` : 5 routes. Banc `tests_contrat_mobile.rs` : file du matin, exclus du jour et « prévenir maintenant » sont jouées (fixtures dorées) ; « je prends » et « traiter » exigent une alerte créée par la tâche de vérification : non jouées (raison dans `NON_JOUEES`), leur forme est figée par les tests des cœurs. Parité web / appli : routes exclues avec raison (`parite_mobile.rs`).

## Reste à faire (web ou plus tard)
Appel à la place de l'intervenant, vigilance, relances, courriers, justificatifs, requalification, tableau personnalisable, mobile pour les alertes précoces.

## Portage sur le registre de modules (2026-12-17)
Le brouillon d'origine ajoutait ses routes à `routes.txt`, ses fixtures à `contrat/mobile/` et un cas dans les tables communes (`ContratMb2*`, `ContratCles*`), et modifiait `Capacites` et `Ecrans`. Il est repris sur l'architecture D1-D3 : routes dans `contrat/mobile/routes.d/<module>.txt`, fixtures dans `contrat/mobile/<module>/` (celles produites par le banc serveur de la PR d'origine, conservées telles quelles), un test de contrat **propre au module** (`ContratModule.verifier`, Kotlin et Swift) qui joue chaque fixture avec le vrai client et vérifie la route, déclaration de visibilité dans le fichier du module et une ligne dans `RegistreModules` / `RegistreEcrans`. Les cas ajoutés au banc serveur (`tests_contrat_mobile.rs`, `parite_mobile.rs`) ne sont pas repris : ils ne couvrent que `routes.txt`. Les routes de ce module sont donc vérifiées côté applis (fixtures figées) mais pas rejouées par le serveur ; à rejouer si le DTO serveur change.
