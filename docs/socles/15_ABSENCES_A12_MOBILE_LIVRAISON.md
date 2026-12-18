# Socle 15, lot A12 : « Mes absences » et « Absences de l'équipe » dans les applis mobiles

Date : 2026-12-05. Branche `claude/mobile-absences-personnel`. Références : D-003 (une appli par plateforme, version quotidienne), D-017 (droits portés par les actions), socle 15 (`15_ABSENCES_PERSONNELS`, lots A0 à A11 versés sur ENT), socle 11 (`docs/MOBILE.md`, contrat MB2).

**Niveau atteint** : *implémenté* ; cœurs Kotlin et Swift *testés* (tests unitaires et décodage du contrat) ; écrans Compose et SwiftUI **non compilés dans le conteneur** (ni SDK Android, ni Swift), à vérifier par les jobs « Android » et « iOS » de la CI. Rien n'est validé sur appareil.

## Ce qui est livré

Un écran **« Mes absences »** pour tout le personnel (profil « personnel » de `Capacites`, sans droit particulier : le serveur n'exige que d'être un agent, `exiger_personnel_abs`) :

| Geste de l'agent | Route (liste blanche MB2) | Règles lues du serveur |
|---|---|---|
| Voir les motifs proposés | `GET /personnels/absences/natures` | liste courte propre à son engagement ; le texte libre n'est proposé que si la nature le permet (jamais pour une nature sensible, R-AP1) |
| Déclarer sa propre absence | `POST /personnels/absences` | sans `agent_id` : soi-même ; dates inclusives en jour de l'établissement ; sans heures : journée entière ; « je préciserai plus tard » = aucune nature ; « je prolongerai » = fin provisoire ; les chevauchements sont signalés, jamais bloquants (ABP-108) |
| Suivre ses absences | `GET /personnels/absences/moi` | états en clair (déclarée, validée, refusée, annulée…) ; décision de l'employeur signalée |
| Prolonger / reprendre plus tôt | `POST …/{id}/prolonger`, `…/{id}/ecourter` | nouvelle dernière journée ; le serveur refuse une fin qui n'est pas plus tardive (resp. plus précoce) |
| Annuler | `POST …/{id}/annuler` | seulement **avant le début** (ABP-113) ; rien n'est supprimé |
| Confirmer une absence signalée par un collègue | `POST …/{id}/confirmer` | état « signalée » seulement ; idempotent |

Confirmation humaine avant l'envoi d'une déclaration (la direction est informée). Clés d'idempotence gardées par intention après un échec incertain (réseau, 5xx, 429) : un nouvel essai identique rejoue au lieu d'enregistrer deux fois ; le message de coupure ne dit jamais « rien n'est parti ».

## Lot 2 : « Absences de l'équipe » (direction, valideurs, vie scolaire)

Écran proposé à qui a l'un des droits `personnels.absences.valider`, `lire_organisation` ou `lire_nature` (D-017 ; affichage seulement, le serveur filtre et refuse).

| Geste | Route | Règles lues du serveur |
|---|---|---|
| Qui est absent un jour donné (veille, aujourd'hui, lendemain, heure de Paris) | `GET /personnels/absences/organisation?du=&au=` | **aucune nature, aucun motif, aucun traitement** (R-AP3, test serveur du banc) ; « à confirmer » tant que l'agent n'a pas confirmé une absence signalée (R-AP46) ; confidentialité renforcée côté serveur (ABP-164) |
| File du valideur | `GET /personnels/absences/a-valider` | absences déclarées ou en instruction, jamais la sienne (R-AP10) |
| Valider | `POST …/{id}/valider` | traitement imposé par la nature ou son défaut ; circuit externe : l'établissement prend en compte |
| Refuser (note facultative, 1 000 caractères) | `POST …/{id}/refuser` | impossible pour une nature non discrétionnaire (R-AP12) ou quand l'employeur décide (R-AP47) : le bouton n'est pas proposé en circuit externe, le serveur tranche le reste (409 lu proprement) |

Une section que le compte n'a pas le droit de lire (403) est simplement absente (un valideur sans `lire_organisation` ne voit pas « Qui est absent », et inversement). Confirmation avant toute décision, clés d'idempotence par intention, message de coupure prudent. Hors mobile : requalifier, instruire, pièces, remplacement, suppléance, compteurs, règles de circuit.

## Choix et limites (à relire)

- **Fin exclusive côté serveur** : une journée entière finit à minuit le lendemain. L'affichage montre le dernier jour réellement absent, en heure de Paris (fuseau supposé de l'établissement, §15 du socle 15 : *à confirmer si un établissement hors métropole est servi*).
- **Saisie des dates au clavier** (`JJ/MM/AAAA`, `HH:MM`) : pas de sélecteur de date natif, pour garder la logique testable hors Android et iOS. Un sélecteur natif peut venir ensuite.
- **L'aide d'affichage** (annulable, modifiable) reprend les tables d'états du serveur ; le serveur reste juge (403 / 409 lus proprement).
- **Hors périmètre mobile (web)** : requalifier, instruire, pièces justificatives, remplacement et suppléance, compteurs, tableau de bord, règles de circuit.
- **Pas de signalement d'un collègue** (`POST /personnels/absences/signalements`) : geste de la direction ou de l'accueil, laissé au web.

## Contrat MB2

- `routes.txt` : 11 routes ajoutées (7 pour « Mes absences », 4 pour l'équipe). Le banc serveur (`tests_contrat_mobile.rs`) les joue avec le professeur du labo (déclarer un jour lointain, prolonger, écourter, relire, confirmer, annuler) puis avec la direction (organisation, file à valider, valider, refuser une seconde absence) ; la parité web / appli les classe « propre à la session » (`parite_mobile.rs`, EXCLUES) avec la raison.
- Fixtures `contrat/mobile/personnels_absences_*.json` produites par le banc ; les cœurs Kotlin (`ContratMb2Test`, `ContratClesTest`) et Swift (`ContratMb2Tests`, `ContratClesTests`) les décodent.

## Tests

- Kotlin `AbsencesPersonnelTest` (8) et Swift `AbsencesPersonnelTests` (miroir) : module réservé au personnel, lecture des dates et heures, mêmes refus que le serveur avant l'envoi, corps minimal, période en jour de l'établissement (heure d'hiver et d'été, fin exclusive), gestes selon l'état et l'heure, routes appelées, clé d'idempotence.
- Compose `EcransComposeTest` : déclarer une absence après confirmation (rien ne part avant), retrouver le suivi ; le valideur voit qui est absent et valide après confirmation.

## Portage sur le registre de modules (2026-12-17)
Le brouillon d'origine ajoutait ses routes à `routes.txt`, ses fixtures à `contrat/mobile/` et un cas dans les tables communes (`ContratMb2*`, `ContratCles*`), et modifiait `Capacites` et `Ecrans`. Il est repris sur l'architecture D1-D3 : routes dans `contrat/mobile/routes.d/<module>.txt`, fixtures dans `contrat/mobile/<module>/` (celles produites par le banc serveur de la PR d'origine, conservées telles quelles), un test de contrat **propre au module** (`ContratModule.verifier`, Kotlin et Swift) qui joue chaque fixture avec le vrai client et vérifie la route, déclaration de visibilité dans le fichier du module et une ligne dans `RegistreModules` / `RegistreEcrans`. Les cas ajoutés au banc serveur (`tests_contrat_mobile.rs`, `parite_mobile.rs`) ne sont pas repris : ils ne couvrent que `routes.txt`. Les routes de ce module sont donc vérifiées côté applis (fixtures figées) mais pas rejouées par le serveur ; à rejouer si le DTO serveur change.
