# Socle 4 — lot A8 « fiche de rentrée » (ADM-63 à ADM-65) et INS-38 : livraison

**Statut** : serveur implémenté, `cargo check` vérifié en local (ent-db, ent-api) ; migration 4010 et scénarios `tests_fiche_rentree` joués par la CI (labo), pas en local.

## Ce qui est livré
* **ADM-63** `fiche_rentree.gerer` ouvre une campagne par année scolaire (sections demandées parmi huit, message, date de clôture prévue) :
  une fiche **par titulaire** de l'autorité parentale, couvrant **tous ses enfants** de l'établissement ; une seule campagne ouverte par année (409).
  Les personnes « ne pas solliciter » (A0-c) ou sous interdiction de communication n'ont pas de fiche (vue `ent_eleve_lien_communicant`).
  La clôture ferme les tâches de la famille et ne supprime rien.
* **ADM-64** le titulaire (compte parent) répond à chaque section « rien n'a changé » ou par une correction (texte court), puis envoie la fiche
  quand toutes les sections ont une réponse. La fiche **n'écrit aucune table de personnes** : le secrétariat lit la correction et la saisit par la
  voie normale du dossier. Une fiche d'un autre titulaire est introuvable (404), jamais « interdite ».
* **ADM-65** `dossier_admin.propositions.traiter` (ou `fiche_rentree.gerer`) : file des fiches par état, détail avec les remarques, traitement,
  dispense (famille injoignable, enfant parti).
* **INS-38** à `inscription.validee`, le consommateur `d9.fiche_rentree_inscription` ajoute l'élève à la campagne ouverte de l'année cible ;
  si le titulaire a déjà une fiche, l'enfant s'y ajoute et la fiche repart « à faire » (rejouable), même dispensée : les « rien n'a changé »
  sont à reconfirmer, les corrections pas encore prises en compte sont gardées (sur une fiche traitée, tout repart).
* **Année** : `AAAA-AAAA` exigé (serveur, contrainte de table, écran), comme l'année cible des inscriptions.
* **Fusion de personnes** : la fiche garde sa personne d'origine ; lecture, réponse, file et tâche suivent `fusionnee_dans` (et la défusion).
* **Écran** : les saisies non enregistrées survivent au rechargement et bloquent l'envoi ; la clôture d'une campagne se confirme.
* **À-faire de la famille** (socle 29) : nature `dos.fiche_rentree`, une tâche par fiche à remplir, fermée à l'envoi, à la dispense et à la clôture.
* Événements `fiche_rentree.ouverte`, `.close`, `.envoyee`, `.traitee` : identifiants et compteurs, jamais de nom ni de remarque.
* Routes : `GET/POST /fiche-rentree/campagnes`, `POST …/campagnes/{id}/clore`, `GET …/campagnes/{id}/fiches`, `GET …/fiches/{id}`,
  `POST …/fiches/{id}/traiter`, `POST …/fiches/{id}/dispenser`, `GET /fiche-rentree/mes-fiches`,
  `PUT …/mes-fiches/{id}/sections/{section}`, `POST …/mes-fiches/{id}/envoyer`.

## Hors lot (déclaré)
Les sections « santé » (34), « autorisations » (18), « photo » et « régime » (2) viendront de ces socles par contrat ; les corrections ne deviennent
pas encore des propositions automatiques (A7, `ent_dossier_proposition`) ; l'élève majeur remplit sa propre fiche (suite).
