# Socle 17, lot AN0 : correctifs urgents des annonces (livraison)

**Date :** 2026-12-04. **Conception :** `docs/socles/17_ANNONCES.md` §29. **Statut :** implémenté et testé en local (labo PostgreSQL 16). **Migrations :** 2340 et 2341 (plage 2340–2359 du socle 17). `MIGRATION_TAG` inchangé (6434).

## Ce qui change

| PD | Défaut | Correctif |
|---|---|---|
| PD-01 | `POST /annonces` avec `confirmer: true` publiait sans aperçu | Refusé (422) : l'aperçu chiffré puis `POST /annonces/{id}/confirmer` est le seul chemin. |
| PD-02 | Un compte élève lisait les annonces « parents » et « classe » | Le compte élève ne lit que les annonces « tous ». |
| PD-03 | Un parent sous interdiction de communication lisait encore les annonces | Lecture famille fondée sur `ent_eleve_lien_communicant` (lien suspendu, échu ou interdit : liste vide). |
| PD-04 | Les aperçus (brouillons) étaient visibles de tout le personnel | `GET /annonces` : un aperçu n'est visible que de son auteur. |
| PD-06, ANN-257 | Un aperçu ne périmait jamais, le public pouvait changer | Échéance 24 h (`apercu_expire_le`, aperçus existants rattrapés) ; à la confirmation le public est recompté, tout écart refuse (« refaites l'aperçu »). |
| ANN-256 | Une annonce aux familles pouvait n'atteindre personne | Refusée dès l'aperçu si aucun élève ou aucun responsable joignable. |
| PD-11 | `ON DELETE CASCADE` sur destinataires de campagne et envois de notification | `RESTRICT` : supprimer un compte n'efface plus la preuve d'envoi. |
| PD-13 | Longueurs en octets (un titre accentué était refusé trop tôt) | En caractères (titre 1–200, corps 1–10 000), plus CHECK en base. |

## Suite du lot AN0 (migration 2341)

| PD | Défaut | Correctif |
|---|---|---|
| PD-07 | L'élève majeur n'était pas destinataire | Un élève majeur ayant un compte reçoit l'annonce en son nom et lit celles qui lui sont adressées ; ses responsables continuent de recevoir (la règle de majorité du socle 4 viendra les exclure). |
| PD-08 | Pas de retrait d'une campagne lancée | `POST /campagnes/{id}/retirer` (motif obligatoire) : statut `retiree`, envois en attente annulés, notifications non lues retirées ; ce qui est déjà parti reste parti. |
| PD-09 | Retrait d'annonce et lancement de campagne sans journal | Entrées de journal interne (acteur, motif, nombre de destinataires) pour `annonce_retiree`, `campagne_lancee`, `campagne_retiree`. |
| PD-12 | Classe par libellé sensible à la casse | Repli par libellé insensible à la casse (la résolution par identifiant l'était déjà). |

## PD-05 : portée de l'auteur (fait)

L'action `annonces.publier` admet désormais les portées **établissement, mes classes, mes groupes et désignés** (comme `sante.envoyer`). Un auteur limité (délégation « annoncer à mes classes ») ne vise que sa classe : audiences « tous », « parents » et « personnels » refusées, destinataires filtrés sur son périmètre (une classe qui n'est pas la sienne n'atteint personne, donc refusée), confirmation et retrait réservés à l'auteur. Les critères composables (niveau, groupe, exclusions) arrivent avec AN1.
