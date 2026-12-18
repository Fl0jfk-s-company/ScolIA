# Socle 5 — écrans web « Périodes d'évaluation » et « Grilles horaires versionnées » (S7) : livraison

**Niveau :** *implémenté + testé en natif* (modèle d'écran, alignement JSON avec le serveur) ; **non validé par Florian ; non prêt pilote** ; parcours navigateur (clavier, 375 px, axe-core) et test contre le vrai backend **non faits** dans ce lot.
**Écrans :** `/web/referentiel/periodisations` et `/web/referentiel/grilles` (sections du référentiel, `SECTIONS`). Routes serveur déjà versées (`structure_periodes.rs`), inchangées. Types partagés `ent-types::structure_periodes` ; test d'alignement dans `ent-api/src/structure_periodes.rs`. Les anciens écrans `referentiel/calendrier` et `referentiel/grille` (routes `/referentiel/*`) restent en place.

## Périodes d'évaluation
- Choix de l'année (courante par défaut), option « Afficher aussi les périodisations archivées ».
- **Contrôle de l'année** (STR-32) : alerte qui nomme les classes sans périodisation d'évaluation, les périodisations incomplètes et celles sans cible ; rien ne s'affiche si tout est en ordre. Le contrôle est relu après chaque écriture.
- **Une carte par périodisation** : usage, cibles dites en clair (par défaut, niveaux nommés, nombre de MEF et de classes ; « Aucune cible » est signalé), tableau des périodes (type, dates, dernier jour de saisie des notes, à défaut la fin de période).
- **Créer** : code, libellé, usage, découpage (trimestres ou semestres : le serveur découpe l'année en parts égales) et cibles (tout l'établissement, niveaux cochés). Les dates se règlent ensuite période par période.
- **Régler une période** : seuls les champs changés partent ; vider l'arrêt des notes ou la date du conseil les efface (`null`) ; case « Décaler aussi la période voisine » (par défaut oui) pour garder une année sans trou ; « Rien n'a changé » si rien ne change. Modifier une période commencée est réservé à la direction et à l'administrateur (le serveur refuse, le refus est affiché).
- **Archiver** avec confirmation ; le serveur refuse tant que la saisie des notes s'appuie sur la périodisation.

## Grilles horaires versionnées
- **Une carte par code de grille**, versions de la plus récente à la plus ancienne : validité, état (en vigueur, à venir, terminée), coupure matin / après-midi, motif, cibles (site, niveau, jours) et créneaux (code, libellé, horaires, nature).
- **Nouvelle version** (préremplie depuis la dernière) ou **nouvelle grille** : code, libellé, date d'effet (aujourd'hui ou plus tard : le passé ne se réécrit pas), coupure facultative, motif, éditeur de créneaux (ajout, retrait), cible (site, niveau, jours cochés ; rien de coché = tout l'établissement, tous les jours). Contrôles de forme côté écran : heures lisibles, début avant fin, aucun chevauchement, code unique, au moins un cours.
- **Remplacer** ou **supprimer** une version qui n'a pas commencé (une version commencée est gelée : aucun bouton ; le serveur la refuse de toute façon).
- **Changer la coupure** à partir d'une date, réservé à la direction et à l'administrateur (bouton masqué aux autres profils ; le serveur reste juge).
- Une grille qui a plusieurs cibles les conserve telles quelles à l'édition (l'éditeur n'en gère qu'une).

## Hors de ce lot
Résolution de la grille à une date (`GET /structure/grille`) et périodes d'une classe (`GET /structure/classes/{id}/periodes`) : lecture seule, pas d'écran dédié ; assignation des périodisations aux MEF et aux classes (seuls « par défaut » et niveaux sont proposés à la création ; `PUT …/cibles` est dans le client) ; tests navigateur et contre le vrai backend.
