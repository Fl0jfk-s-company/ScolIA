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
- **Non fait** : notification de la direction à l'opposition (elle voit la liste dans la fiche de la sortie) ;
  l'issue « en suspens » n'est pas un état distinct, c'est l'absence de décision.

Suite : lot VE-B (clôture, liste officielle, bon cuisine, export comptabilité, désistement, purge,
fonction d'urgence).
