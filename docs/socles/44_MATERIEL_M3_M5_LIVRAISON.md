# Socle 44, lots M3 à M5 — livraison (2026-12-09)

Conception : `docs/socles/44_MATERIEL.md` (§10). Base : lots M1, M2 et M2b (migration 4400, PR 419).

## Livré

### M3 — réservation de matériel mobile, prêt à une classe (migration 4401)
- `ent_materiel_bien.reservable` : un gestionnaire marque un bien (chariot de tablettes, vidéoprojecteur mobile) réservable ; il ne peut plus le démarquer tant qu'une réservation à venir existe.
- `ent_materiel_reservation` : plage de 14 jours au plus, **aucun chevauchement même en concurrence** (contrainte d'exclusion `gist`, comme les salles, ND-01) ; confirmée d'emblée, annulable par son auteur ou un gestionnaire (R-M7 : aucun message envoyé). Un bien non réservable, hors service, perdu, réformé ou **prêté sur la période** (prêt ouvert, retard compris) ne se réserve pas (R-M3).
- Les heures du formulaire web sont des heures murales de l'établissement : le serveur applique le fuseau de l'établissement (`ent_etablissement_parametre.fuseau`, Paris par défaut). Les clients qui connaissent l'instant envoient `debut` et `fin` en UTC ; mélanger les deux formes est refusé.
- Le planning ne montre **jamais le nom** du demandeur : seulement `mienne`.
- Prêt à une **classe** (`ent_materiel_pret.classe_id`) : un responsable agent nommé est obligatoire (`responsable_user_id`) ; l'emprunteur est un élève, un agent OU une classe (contrainte en base) ; un seul prêt ouvert par bien tous genres confondus ; le responsable voit le prêt dans « Mon matériel ».
- Routes : `POST /materiel/biens/{id}/reservable`, `GET /materiel/reservables`, `GET|POST /materiel/reservations`, `POST /materiel/reservations/{id}/annuler`.

### M4 — import, inventaire par pointage, étiquettes (migration 4402)
- **Import du tableur** (`POST /materiel/import`) : CSV (séparateur `;`, `,` ou tabulation, guillemets respectés), colonnes étiquette et libellé obligatoires, catégorie, numéro de série, lieu et date d'acquisition facultatifs ; **tout ou rien** (une ligne en erreur et rien n'est créé) ; simulation par défaut (`appliquer = false`) avec rapport par ligne ; étiquette déjà présente signalée et ignorée, jamais écrasée ; 2 000 lignes au plus.
- **Inventaire par pointage** : un seul inventaire ouvert par établissement ; pointage par étiquette (répété = sans effet, ajout seul) ; liste des « non retrouvés » ; **la clôture ne change l'état d'aucun bien** : la perte se déclare par le geste explicite « Déclarer perdu » (conception §4.9, aucune disparition silencieuse). Un bien perdu qui est pointé est signalé « à examiner ».
- **Étiquettes** (`GET /materiel/etiquettes`) : étiquette, libellé, lieu et contenu du code `MAT:<étiquette>` ; impression par la page (le scan par l'appli mobile est le lot M6).
- Le journal du bien enregistre `importe` et `pointe` (contrainte d'action élargie).

### M5 — tableau de bord et départ d'un élève (aucune migration)
- `GET /materiel/tableau` : parc par catégorie (en service, en réparation, perdus, réformés, prêtés, anciens = acquis depuis 8 ans ou plus), prêts en retard, demandes ouvertes et urgentes, réservations à venir, restitutions à faire. Des comptes seulement, aucun nom d'élève.
- `GET /materiel/restitutions` : matériel encore prêté à un élève **sorti ou archivé** (statut de l'élève, socle 2). **Listé, jamais bloquant, jamais notifié ni facturé** (R-M7, R-M8, §4.2) ; le retour se fait par le geste habituel.
- Choix de réalisation : la « tâche de restitution » est une liste calculée à la demande plutôt qu'une ligne créée par un événement du socle 3, ce qui évite un couplage entre socles et ne peut pas se périmer ; le tableau de bord en affiche le compte.

## Droits
Inchangés (hypothèse [H] de la conception) : gérer = `agenda.lieux.gerer`, signaler, réserver et annuler les siennes = `agenda.lieux.lire`. Les actions `materiel.*` propres restent à créer quand Q-M1 sera tranchée.

## Écrans web
Page « Matériel » : réserver du matériel et planning (tout le personnel), tableau de bord, bouton « Ouvrir à la réservation », import du tableur (simulation puis import), inventaire par pointage avec écarts et « Déclarer perdu », étiquettes à imprimer, matériel à récupérer après un départ.

## Testé
- Tests d'intégration de base `tests_materiel_m3`, `tests_materiel_m4`, `tests_materiel_m5` (droits, réservations concurrentes et contiguës, annulation, démarquage refusé, heures murales, prêt à une classe, import tout ou rien et rejeu, pointage, clôture sans effet sur les biens, tableau, restitution au départ) ; tests purs (plage de réservation, analyse du tableur, libellés web).
- Les migrations 4401 et 4402 ont été rejouées deux fois sur une base jetable, et la contrainte de chevauchement vérifiée à la main.
- **Limite de cet environnement** : la compilation du binaire de tests de `ent-db` dépasse la mémoire disponible ; les tests d'intégration de base n'ont pas tourné localement avant la CI.

## Reste (lot M6)
Mobile (Android et iOS) : scan d'étiquette (caméra) et signalement de panne. Choix de la classe dans le formulaire de prêt du web. Actions de catalogue `materiel.*`.

## Contre-revue (2026-12-09) : corrigé et limites connues
- Corrigé : un bien réservé sur la période d'un prêt ne se prête plus (le gestionnaire annule d'abord la réservation) ; l'intitulé libre d'une réservation n'est lu que par son auteur et les gestionnaires (les autres lisent « Occupé »).
- Limite connue : l'API de prêt vérifie que l'emprunteur agent (ou le responsable de classe) est membre de l'établissement, pas qu'il est agent ; l'écran ne propose que des agents. À durcir avec les actions `materiel.*` (Q-M1).
- Limite connue : les « attendus » d'un inventaire et ses écarts sont calculés sur l'état courant des biens, pas figés à l'ouverture ; un inventaire clos garde donc des écarts qui peuvent évoluer. À figer si la direction veut un procès-verbal d'inventaire.
- Limite connue : l'import ne lit pas les cellules entre guillemets contenant un retour à la ligne (la ligne est refusée, rien n'est créé).
- Limite connue : pas d'index unique empêchant en base deux demandes d'intervention ouvertes sur le même bien (le doublon est évité par le code, sauf concurrence exacte).
