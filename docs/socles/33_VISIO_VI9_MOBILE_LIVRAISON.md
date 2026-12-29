# Socle 33, lot VI9 : la visio sur mobile, et « Déclarer un accident » (livraison)

**Statut : implémenté ; cœurs Kotlin et Swift testés ; écrans Compose et SwiftUI à compiler par la CI ; rien d'essayé sur appareil ni contre un serveur média réel.**

## Visio (Android et iPhone)
| Geste | Route |
|---|---|
| Salles du jour (cours, rendez-vous, réunions, conseils) ; l'enseignant voit la famille attendue | `GET /visio/du-jour`, `GET /rencontres/mes-creneaux` |
| Appels reçus (personnels), relus toutes les 5 s à l'écran : répondre ou refuser | `GET /visio/appels/entrants`, `POST /visio/appels/{id}/reponse` |
| Appeler depuis une conversation entre collègues (confirmation) | `POST /visio/appels/conversation/{id}` |
| Entrer, salle d'attente (redemande toutes les 7 s), image et son | `POST /visio/salles/{contexte}/{id}/rejoindre` |
| Présents ; l'hôte admet ou refuse nom par nom et termine pour tous (confirmation) | `GET /visio/sessions/{id}`, `POST …/admission`, `POST …/terminer` |
| Sortie notée quand on quitte l'écran | `POST /visio/sessions/{id}/quitter` |

Le jeton média n'est ni conservé ni journalisé. L'entrée se juge au serveur, salle par salle.

**Hors périmètre, comme au web** : être sonné hors de l'écran (pas de fournisseur de notification choisi), main levée, chat de salle, partage d'écran, sous-groupes, invitations d'un extérieur.
Le bouton « Rejoindre » de l'écran Rencontres reste caché (un créneau ne dit pas s'il est en visio) : la famille entre par « Visio », comme au web.

## Déclarer un accident d'élève (socle 34)
Module visible avec `sante.registre.saisir`, `sante.premiers_secours` ou `sante.module.gerer` ; le serveur juge aussi le module santé. Élève cherché (`GET /eleves/search`), date et heure de Paris préremplies, lieu, circonstances, premiers soins, témoins, suites, confirmation puis `POST /sante/accidents`. La déclaration à l'assurance part « à faire » et se suit sur le web, comme les corrections, l'annulation et l'export. Aucune copie sur le téléphone. Si la réponse du premier envoi se perd, un nouvel essai dit que la fiche avait déjà été reçue, sans la créer deux fois ni laisser croire à un échec.

## Contre-revue du 2026-12-28
« Appeler » n'apparaît qu'avec le droit `visio.appeler`, comme au web. Quitter l'écran pendant la demande d'entrée note aussi la sortie : sans cela, les collègues continuaient à être sonnés par une salle vide. L'écran reste allumé pendant une visio, et tourner un téléphone Android ne coupe plus la salle ni n'efface une saisie en cours. Sur iPhone, changer d'onglet ferme la salle.
