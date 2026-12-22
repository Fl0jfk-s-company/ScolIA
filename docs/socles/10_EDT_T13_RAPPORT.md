# Socle 10 — lot T13 (demandes des professeurs) — rapport de code

Empilé sur T7 (branche `claude/project-thread-75i3xb`). Conception : `docs/socles/10_EMPLOI_DU_TEMPS.md` §13, EDT-180 à EDT-185, CL-59, S-80, Q-EDT13.
**Niveau : implémenté ; tests labo écrits (voir l'état d'exécution ci-dessous) ; CI GitHub non lancée ; non validé par Florian, pas prêt pilote.**

**Principe : un professeur demande, il ne modifie pas.** Il ne vise que SES séances (sinon 404, l'existence de la séance d'un collègue n'est pas révélée). Une demande refusée, annulée ou refusée par le collègue (CL-59) ne change rien à l'emploi du temps.

| Action | Route | Service | Droit |
|---|---|---|---|
| 180 déplacer, 182 salle, 183 rattrapage | `POST /edt/demandes` | `edt_demande_deposer` | `edt.demande_faire` (professeur) |
| 181 échange : le collègue répond | `POST /edt/demandes/{id}/echange` | `edt_demande_repondre_echange` | `edt.demande_faire` |
| 185 mes demandes, retirer | `GET /edt/demandes`, `POST …/{id}/annuler` | `edt_demandes_mes`, `edt_demande_annuler` | `edt.demande_faire` |
| 184 file de l'adjoint, accepter ou refuser (motif obligatoire) | `GET /edt/demandes/file`, `POST …/{id}/decision` | `edt_demandes_lister`, `edt_demande_traiter` | `edt.demande_traiter` (direction, secrétariat) |
| S-80 interrupteur | `GET/PUT /edt/demandes/reglage` | `edt_demande_reglage_lire/ecrire` | lire : `edt.demande_traiter` ; écrire : `edt.demande_reglage` (direction) |

**Application** : l'acceptation passe par le même chemin que la saisie directe (`edt_modifier_seance_conn`) : mêmes contrôles du §9.3, journal du réel avec l'origine `demande` et `origine_ref` = la demande, clé d'idempotence `demande-{id}` (un rejeu n'écrit pas deux fois), **forçage d'un conflit dur impossible**. Si un conflit dur subsiste, la demande reste en attente et l'adjoint reçoit les conflits (journal `bloquee`). La modification et la décision sont écrites dans **une seule transaction**, demande verrouillée : une annulation simultanée attend, puis reçoit 409. Déplacement → `Deplacement`, salle → `ChangementLieu`, rattrapage → `Ajout` (cours de la séance à rattraper).

**Auto-acceptation (S-80, Q-EDT13)** : un seul interrupteur par établissement, **par défaut oui** : une demande de **salle** dont l'aperçu ne montre aucun conflit ni avertissement est appliquée à l'instant (`auto = true`). Déplacements, rattrapages et échanges restent soumis à l'adjoint.

**Échange** : états `en_attente_collegue` → (collègue accepte) `en_attente_adjoint` → `acceptee`, ou `refusee` par le collègue. L'adjoint ne peut pas court-circuiter le collègue (409). **Limite assumée** : l'acceptation par l'adjoint enregistre l'accord des trois parties et publie `edt.echange_accepte`, mais n'applique PAS la permutation : deux séances à permuter se gênent mutuellement (public, lieu) tant qu'une primitive transactionnelle de permutation n'existe pas (T8/T12). L'adjoint la réalise avec les modifications du lot T3.

**Données** : migration `457_edt_t13_demandes` (tables `ent_edt_demande` à colonnes typées par nature et contrainte de forme, `ent_edt_demande_journal` en ajout seul sans texte libre, `ent_edt_demande_reglage` ; RLS posée dans le même fichier, enregistrée juste après 456). Une demande vivante par séance et par nature (index unique partiel : deux clics = une demande). Rien ne se supprime. Aucune colonne JSON ni tableau. Événements : `edt.demande_deposee`, `edt.demande_decidee`, `edt.echange_accepte` (identifiants seulement, ni raison ni nom).

**Tests** : `tests_edt_t13.rs` — 5 scénarios Postgres (déplacement demandé puis accepté avec origine `demande`, doublon 409, droits, journal en ajout seul ; refus et annulation sans effet ; échange en trois temps et refus du collègue ; salle auto-acceptée, conflit laissé à l'adjoint, interrupteur coupé, droit du réglage ; rattrapage et formes invalides) + test des droits par défaut (`edt_t13_modeles_par_defaut`) + spécifications de la matrice de séparation (`edt-demandes-*`).

**Limites** : pas de notification du collègue ni de l'adjoint par un message (les événements sont publiés, le socle de notification les consommera) ; l'écran de suivi et la file de l'adjoint sont en T12, mais le dépôt d'une demande n'a pas d'écran ; une demande ne porte que sur une séance (pas de série) ; la séance d'un remplaçant n'est pas demandable par le remplaçant (la séance reste au titulaire) ; l'auto-acceptation ne couvre que la salle.
