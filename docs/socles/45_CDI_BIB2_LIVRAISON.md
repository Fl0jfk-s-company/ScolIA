# Socle 45 (CDI), lot BIB2 : le prêt au comptoir (livraison)

**Date :** 2026-12-05. **Branche :** `claude/project-thread-5xxthl`. **Conception :** `docs/socles/45_CDI.md` §10, §20 (R-CDI1, 2, 4, 7, 9, 21, 23), §25. **Migrations :** 2902, 2903. `MIGRATION_TAG` inchangé. Dépend de BIB1 (même PR). Aucun écran.

## Ce qui change

| Élément | Livré |
|---|---|
| Catégories (CDI-103) | cinq catégories (élève collège, lycée, interne, personnel, intervenant) amorcées avec les valeurs par défaut de D-023 (élève : 3 documents, 21 jours, 1 prolongation ; personnel : 10, 56 jours) ; réglables avec verrou optimiste, bornes contrôlées ; règle par nature (DVD, CD, revues : 7 jours par défaut ; une règle explicite l'emporte, y compris « non prêtable »). |
| Cartes (R-CDI9) | jeton opaque de 64 caractères, rendu **une seule fois** à l'émission ; seule l'empreinte (sel d'établissement + SHA-256) est en base ; réémettre révoque l'ancienne ; carte inconnue ou révoquée : même refus. Le jeton voyage dans le corps des requêtes, jamais dans une URL. |
| Prêt (CDI-151) | scan carte + exemplaire ; contrôles purs (`domain-eleve::refus_pret`) : statut, nature prêtable, maximum, retard ; **R-CDI7** : retard ou maximum bloquent le prêt suivant seulement, levés par une dérogation motivée (consignée en fait) ; un exemplaire déjà prêté ne se prête jamais, même avec dérogation ; un seul prêt ouvert par exemplaire garanti en base. |
| Retour (CDI-152) | n'importe où, jamais bloquant ; état constaté ; « hors service » envoie l'exemplaire en réparation ; un retour sans prêt connu est une **anomalie** consignée. |
| Prolongation (CDI-153) | limitée par la catégorie ; repart de la plus tardive de l'échéance et d'aujourd'hui ; durée selon la nature. |
| Déliement (R-CDI2) | `cdi_prets_delier` : les prêts rendus depuis plus que le délai de l'établissement (30 jours par défaut, ≤ 120) perdent leur emprunteur ; perdus et sans suite le gardent. Les faits de prêt n'ont aucune colonne d'emprunteur. |
| Comptoir | identité minimale (nom, prénom, catégorie, comptes) et prêts en cours avec titres, **pour un emprunteur identifié par sa carte seulement** : aucune liste de retardataires n'existe (R-CDI4). |
| Droit | `cdi.preter` : donné au seul administrateur par défaut (R-CDI1 : la direction ne lit pas les prêts d'un élève) ; attribué au modèle « Documentaliste » et « Comptoir CDI » dans l'établissement. |
| API | `GET/POST /cdi/categories`, `PUT /cdi/categories/{id}`, `POST /cdi/cartes`, `POST /cdi/cartes/{personne_id}/revocation`, `POST /cdi/comptoir/emprunteur`, `POST /cdi/comptoir/prets-en-cours`, `POST /cdi/prets`, `POST /cdi/retours`, `POST /cdi/prets/{id}/prolongation`, `POST /cdi/prets/deliement`. |

## Choix par défaut, à relire

1. **Déliement lancé à la demande** (route ou appel serveur) : la planification quotidienne arrive avec le branchement des tâches du serveur.
2. **Échéance sans calendrier** : elle ne saute pas encore les vacances ni les jours de fermeture (R-CDI8, R-CDI24) : lien avec le calendrier du socle 5, lot suivant.
3. **Catégorie portée par la carte** : un élève interne reçoit une carte `eleve_interne` à l'émission ; le calcul automatique depuis le dossier (niveau, régime) viendra avec BIB3.

## Reste de BIB2 (non fait ici)

Dérogation de masse, journal d'accès aux listes nominatives (R-CDI26), réservations et file d'attente (CDI-155 et suivants, avec BIB3), relances graduées (BIB3 : dépendent du socle 8), perte et facture (BIB7), écrans du comptoir.

## Tests

- `domain-eleve::cdi` (+2) : contrôle du prêt, règles par défaut et échéance.
- `ent-db::tests_cdi_bib2` (3, base locale) : droits et jeton opaque ; prêt, maximum, dérogation, double prêt, prolongation, retard, retour, anomalie, exemplaire hors service, prêt clos immuable ; déliement et durée des DVD.
