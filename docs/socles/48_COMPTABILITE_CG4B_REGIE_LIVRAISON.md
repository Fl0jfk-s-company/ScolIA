# Socle 48 — régie d'avances (CG4b, suite) : migration 3103, serveur, droits, écran web

**Niveau : implémenté + testé en local (voir « Vérifications »). Non validé par Florian, pas prêt pilote.**

Sources : `conceptions/LOTS_COMPTA_FICHES_CODE.md` §CG4b, `48_COMPTABILITE.md` (CGA-170 régie d'avances, CGA-187 justificatif sous 48 h, S-4815 plafond de dépense en espèces 150 €, RC-22). La régie des collectivités publiques (CG12) reste hors périmètre.

## Ce que fait la régie
- **Une régie = un régisseur désigné + une avance** : code, libellé, plafond d'avance, plafond par dépense (150 € par défaut), délai de justificatif (48 h par défaut). Un régisseur n'a qu'une régie active (index unique) ; changer de régisseur est refusé tant qu'une dépense attend justificatif, validation ou régularisation.
- **Avance** (débit 543000 / crédit 512000), **reconstitution** (jusqu'au plafond d'avance seulement), **restitution** (au plus les espèces attendues). L'avance initiale ne se consent qu'une fois. Les mouvements sont en ajout seul, chacun avec son écriture validée.
- **Dépense** (numéro `RD-AAAA-NNNNN`) saisie par le seul régisseur désigné : refusée au-dessus du plafond par dépense, au-delà des **espèces attendues** (solde du 543 moins dépenses en attente moins refusées), dans le futur, ou de plus de 31 jours. **Blocage** : tant qu'un justificatif manque après l'échéance (saisie + délai), le régisseur ne saisit plus rien.
- **Justificatif** : photo (ou PDF) contrôlée par la politique de fichiers du serveur (type réel par signature binaire), clé d'objet produite par le serveur, empreinte au registre `ent_objet`. Déposé à la saisie (dépense « à valider ») ou plus tard (« à justifier » → « à valider »). Un dépôt après l'échéance est signalé « en retard ». Lecture par lien court pré-signé, réservé au comptable, aux lecteurs de la comptabilité et au régisseur de la régie.
- **Décisions du comptable (`regie.gerer`)** : valider (choix d'un compte de charge de classe 6 : écriture débit charge / crédit 543000 à la date de la dépense, validée), refuser avec motif (le régisseur est notifié ; la dépense n'est jamais comptabilisée et reste « à la charge du régisseur » dans les soldes), constater la régularisation d'une dépense refusée (sans écriture), annuler avec motif. Personne ne valide sa propre dépense (R-CG23). Rien ne se supprime.
- **Relances** (CGA-187) : `POST /comptabilite/regies/relances` (comptable) et `cg_relancer_retards_regie_systeme` (tâche planifiée) relancent le régisseur dont un justificatif manque après l'échéance : trois relances au plus, espacées de 24 h, idempotent.
- **Clôture** : refusée tant qu'il reste une dépense à justifier, à valider ou refusée ; l'avance restante est restituée à la banque dans la même transaction.
- Les schémas comptables (`regie_avance`, `regie_restitution`, `regie_depense`) sont créés au premier usage pour les entités existantes (comme l'avoir fournisseur).

## Droits (D-017, aucun rôle par défaut)
`regie.gerer` (créer, désigner, avance, reconstitution, restitution, valider, refuser, régulariser, relancer, clôturer) et `regie.depenser` (saisir, déposer le justificatif, annuler sa dépense en attente). `comptabilite.lire` lit toutes les régies ; le régisseur ne voit que la sienne ; toute autre personne reçoit « introuvable » ou « interdit ».

## Routes
`/comptabilite/regies` (GET, POST), `/comptabilite/regies/{id}` (GET, PUT), `…/{id}/{mouvements|avance|reconstitution|restitution|clore|depenses}`, `/comptabilite/regies/depenses` (GET), `…/depenses/{id}/{justificatif|justificatif/lien|valider|refuser|regulariser|annuler}`, `/comptabilite/regies/relances`.

## Web
`/web/comptabilite/regie` (entrée « Régie d'avances » pour `regie.gerer` ou `regie.depenser`) : régies et soldes en phrases, alertes (retard, refus, reconstitution), création, mouvements d'avance, clôture, saisie de dépense avec photo (champ fichier avec capture), dépôt du justificatif, décisions du comptable, relance des retards.

## Planification et mobile
- **Relances quotidiennes** : `cg_relancer_retards_regie_systeme` est appelée par le planificateur horaire existant (`passages_quotidiens_etablissement_a`, compteur `regie_relances` du bilan) ; trois relances au plus, espacées de 24 h, donc idempotent d'un passage à l'autre.
- **Mobile** (Android et iOS, ordre d'affichage 250) : module « Régie d'avances » visible du personnel qui détient `regie.depenser` ; liste de la régie et des dépenses, saisie d'une dépense (montant, objet, commerçant, date du jour) avec photo du ticket facultative, dépôt ou remplacement de la photo du justificatif, clé d'idempotence par saisie. Contrat : `contrat/mobile/routes.d/regie_avances.txt` et fixtures `contrat/mobile/regie_avances/`.

## Hors lot
- Mobile hors régisseur : création, avance, validation et clôture restent sur le web (D-003) ; le tronc commun de la comptabilité mobile (CG-M1) reste à coder.
- Rapprochement des tickets par OCR ; régie publique (CG12) ; compte de charge proposé automatiquement à partir de l'objet.

## Limites connues (contre-revue)
- Le motif d'un refus est écrasé si la dépense est ensuite régularisée ou annulée (le journal des gestes n'accepte que des codes) : à conserver par une colonne dédiée.
- Une dépense validée après la clôture de l'exercice de sa date échoue (écriture impossible) : elle ne peut alors qu'être refusée.
- Un nouveau justificatif ne purge pas l'ancien objet (conservation à régler avec la politique de rétention).
- Un gestionnaire qui est aussi régisseur ne valide, ne régularise ni n'annule sa propre dépense ; le régisseur n'annule plus une dépense sans justificatif passé le délai.

## Vérifications
3 scénarios labo et 5 tests unitaires serveur, 8 tests web, 72 tests de droits, Clippy `-D warnings` serveur et web propres. Non exécuté : suite complète d'`ent-db`, build wasm, tests Kotlin et Swift (pas de Gradle ni de Xcode ici ; relus contre les écrans voisins).
