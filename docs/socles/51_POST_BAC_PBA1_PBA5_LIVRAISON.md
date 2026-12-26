# Socle 51 — PBA1 (statut d'apprenant daté) et PBA5 (boursiers, CROUS) : routes, web, mobile

État : **implémenté et testé en local** (pas validé par Florian, pas prêt pilote). Les services `ent-db` existaient déjà
(`postbac_pba1.rs`, `postbac_pba5.rs`) ; ce lot les expose.

## Routes (`ent-api`)
- `postbac_statut.rs` : `GET/POST /postbac/eleves/{id}/statut` (historique, première période), `POST …/statut/changer`,
  `POST …/statut/{statut_id}/annuler` (changement à venir seulement), `GET/POST /postbac/statut/reprise` (proposition puis
  application ; « autre » jamais converti seul), `GET /postbac/mon-statut` (libre-service de l'apprenti, sans droit de catalogue,
  il ne lit que son propre compte élève).
- `postbac_crous.rs` : boursiers (déclarer, retirer, sans échelon), dispenses (direction), procédure contradictoire (demande,
  conclusion), liste CROUS (préparer, lire, ajouter ou retirer une ligne, signer par la direction, constater la transmission).
  Toutes les règles restent dans `ent-db` (R-PBA19 à R-PBA21).

## Web (`/web/postbac/statut`, `/web/postbac/crous`)
Historique daté d'un élève et changement de statut, reprise de l'existant ; boursiers et dispenses, procédure contradictoire,
liste CROUS. L'écran CROUS travaille sur l'année courante : étudiants cherchés par leur nom, demandes de justificatif listées (réponse
reçue puis conclusion), noms sur la liste, signature et transmission confirmées. Entrées de navigation selon les droits `eleves.scolarite.gerer` et `postbac.crous`.

## Mobile
Android et iOS : section « Mon statut » dans le module Apprentissage (lecture seule, apprenti). Le reste (changements, liste
CROUS) est une tâche d'administration et reste sur le web (D-003). Aucun nouveau module : l'empreinte des espaces est inchangée.

## Hors lot
Seuil d'assiduité (S-5100), alerte « boursier passé en apprentissage » (PBA-159), réponse de l'étudiant en libre-service (PBA-154),
événements `postbac.*`, liste des boursiers déclarés, réouverture d'une liste signée après rechargement de la page.
