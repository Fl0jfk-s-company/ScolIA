# Socle 42 — Voyages : engagement des familles (lot VE-A)

**Statut : implémenté (serveur, web) ; testé en CI ; mobile à la suite.**

Alignement sur le circuit « v2 » de la branche `main` (lue seulement), adapté à l'ENT : **aucun lien
personnel ni page publique**. Tout se passe dans l'espace famille (décision de Florian, 2026-12-19).

- L'organisateur (droit `VoyagesParticipants`) voit un **aperçu** (invitations à émettre, déjà actives,
  titulaires sans compte, élèves sans titulaire), puis **envoie après confirmation** : une invitation
  par titulaire avec compte, notification à texte fixe (sans nom d'élève). Les titulaires sans compte
  signent au guichet (moteur d'exigences V1).
- Le titulaire voit « Sorties à signer » dans l'écran des sorties, lit (ouverture tracée), télécharge
  le `.ics`, **accepte ou refuse**. La signature passe par `voyages_autorisation_decision_recue` (V1) :
  un désaccord est tranché par la direction comme avant. L'empreinte de ce qui a été montré est conservée.
- Suivi par élève et révocation (par élève ou pour toute la sortie).
- Table `ent_sortie_invitation` (RLS par établissement, migration 746). Pas de limite de places ni de
  tirage au sort (la branche `main` n'en a pas).

## Lot VE-A2 : les deux écrans restants (web)

- **Décision de la direction en cas de désaccord** (`GET /voyages/{id}/desaccords/en-attente`, droit
  `voyages.autoriser`) : la fiche de la sortie liste les élèves dont les responsables ne sont pas d'accord
  (avec l'auteur du désaccord, visible de la direction seule). Trois issues : **lever le blocage** avec un
  motif obligatoire (`desaccords/{pid}/decision`), **retirer l'élève** de la sortie, ou **laisser en suspens**
  (l'élève reste bloqué). Une décision prise ne se rejoue pas.
- **Guichet papier du secrétariat** (`GET /voyages/{id}/signataires`, droit `voyages.participants`) : on
  choisit l'élève (seuls ceux dont l'autorisation reste à recueillir), le signataire (calculé par le serveur :
  titulaires avec autorité parentale, ou l'élève majeur), la décision portée par le coupon et **la date du
  coupon**. L'écran propose d'ouvrir la campagne si elle ne l'est pas. Pas de scan depuis le web pour
  l'instant (facultatif côté serveur).
- Aucune règle nouvelle : écriture par `voyage_desaccord_decider` et `voyage_autorisation_guichet` (V1).
- **Opposition d'un responsable depuis son espace famille** (`POST /voyages/{id}/engagement/{participant}/opposition`) :
  possible quand l'autre titulaire a déjà accepté et que lui n'a pas répondu ; confirmation en deux temps à
  l'écran ; l'élève est bloqué jusqu'à la décision de la direction ; aucun titulaire n'est informé de la
  position de l'autre ; pas de doublon. Le fait posé est le même que la déclaration par la gestion.
- **Scan du coupon** depuis le web (PDF ou image, 10 Mo) : contrôlé par le serveur (politique de dépôt commune).
- **Non fait** : l'issue « en suspens » n'est pas un état distinct, c'est l'absence de décision.

## Lot VE-A3 : la direction est prévenue d'un désaccord

- Quand un désaccord est posé (opposition d'un responsable depuis son espace famille, ou déclaration par la gestion),
  les porteurs du droit `voyages.autoriser` (calculés, délégations comprises) reçoivent l'avis par le **service de
  notifications** (message dans l'ENT, puis e-mail et push selon leurs préférences) : `voyages_desaccord_avis.rs`,
  qui s'appuie sur `notif_modules` (PR 714). Texte **neutre** : ni élève, ni responsable, ni sortie ; la cause et
  l'auteur ne se lisent que dans l'écran de la direction. La personne qui a elle-même déclaré le désaccord n'est pas
  prévenue de son propre geste. Aucun titulaire n'est prévenu (la mère ne sait pas que le père s'est opposé).
- **À faire** : nature dérivée `voyages.desaccord_a_decider` (file `voyages.direction`, droit `voyages.autoriser`,
  montée à 48 h, échéance au départ de la sortie), relue à la source dans la même transaction : ouverte à la pose,
  fermée à la décision ; le rapprochement toutes les 10 minutes rattrape un état changé autrement (sortie annulée,
  élève retiré). L'index ne porte aucun nom (R-PO5, R-SV18).
- Idempotent : clé métier `voyages:desaccord:{participant}:{rang de la déclaration}`.
- Test base : `ve_a2_un_titulaire_s_oppose…` (avis une fois, tâche ouverte puis fermée, texte sans nom).

## Revue du parcours de `main` (2026-12-19) : ce qui reste vraiment

Relecture du document d'écarts du 2026-12-19 contre ENT. Plusieurs écarts classés « absents » **existent déjà** :

| Écart | État dans ENT |
|---|---|
| Fonction d'urgence (contacts, fiche confidentielle journalisée) | **Couverte** par le socle santé S7 : `sante_sortie_fiches_hors_ligne_for_actor` (encadrants de la sortie seulement, joignables autorisés, trace avant réponse, effacement après le retour) |
| Liste des participants | Export tableur journalisé (`voyage_participants_csv`) ; pas de PDF « liste officielle » |
| Récapitulatif comptabilité, désistement, purge | Export argent journalisé (`voyage_argent_export`), désistement et retrait (`voyage_participant_desister`), purges planifiées des exports et du journal |
| Bon cuisine | Socle restauration de sortie (`voyages_restauration_repo.rs` : repas, avis, avenants) |
| Invitation par lien personnel, page publique | **Écarté** (décision de Florian, 2026-12-19 : tout dans l'espace famille) |

**Écarts restants, non codés dans ce lot** (à ouvrir comme lots) :
1. `inscription_limite` est enregistrée mais **jamais appliquée** : ni clôture automatique, ni clôture anticipée, ni alerte
   « signatures encore bloquantes à la date limite » (nouveau code de rappel : migration de `ent_sortie_rappel`).
2. Liste officielle en PDF (nouveau type de `ent_sortie_document` : migration).
3. « Tout marquer comme lu » sur les messages de séjour.
4. Mobile de l'encadrant et de la famille (opposition, avis) : à la suite de la 683.

Suite : lot VE-B (clôture, liste officielle, bon cuisine, export comptabilité, désistement, purge,
fonction d'urgence).
