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

Suite : lot VE-B (clôture, liste officielle, bon cuisine, export comptabilité, désistement, purge,
fonction d'urgence).
