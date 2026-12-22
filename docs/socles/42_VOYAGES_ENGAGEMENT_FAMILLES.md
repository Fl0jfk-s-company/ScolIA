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
  possible tant que l'on n'a pas soi-même signé, que l'autre titulaire ait accepté, refusé ou rien répondu (même
  réponse dans tous les cas, pour ne rien révéler de sa position) ; confirmation en deux temps à l'écran ; l'élève
  est bloqué jusqu'à la décision de la direction ; aucun titulaire n'est informé de la position de l'autre. La
  répéter ne change rien ; une opposition déjà tranchée ne se rejoue pas. Le journal de la sortie et l'historique
  du participant ne nomment pas le titulaire qui s'oppose. La liste des sorties de la famille ne dit ni « prêt »
  ni « bloqué » (cela dirait ce que l'autre a fait).
- **Signatures contradictoires** : la dernière du signataire est celle datée le plus récemment (date de signature,
  puis date de saisie) : un vieux coupon saisi en retard n'efface pas un refus plus récent. Le guichet propose
  aussi les élèves dont l'autorisation est déjà remplie, pour saisir le refus papier du second responsable.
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

## Lot VE-A4 : clôture des inscriptions, liste officielle, messages de séjour lus (migration 748)

- **Clôture** : les inscriptions sont closes quand `inscription_limite` est dépassée (jour de l'établissement) ou que l'organisateur
  les **clôture par anticipation** (`POST /voyages/{id}/inscriptions/cloture`, réouverture `…/reouverture`, état `GET …/inscriptions` ;
  droit de gérer les participants ; sortie facultative). Close, une famille ne peut plus **accepter** depuis son espace (le refus et
  l'opposition restent possibles) ; le guichet papier du secrétariat et le désistement restent ouverts. Une clôture anticipée ne se
  rouvre pas si la date limite est dépassée : il faut d'abord la modifier. L'aperçu d'engagement dit si c'est clos.
- **Alerte** : le passage quotidien des rappels (`signatures_en_attente`) prévient le porteur **une fois** si, inscriptions closes,
  des autorisations manquent encore pour des élèves inscrits.
- **Liste officielle** (`POST /voyages/{id}/liste-officielle/pdf`) : élèves qui partent (nom, prénom, classe) et accompagnateurs, PDF
  rendu par le serveur, journalisé, même droit que l'export tableur ; type de document `liste_officielle`.
- **Tout marquer comme lu** (`POST /voyages-messages/lus`, bouton dans « Sorties à signer ») : les seuls messages de séjour (`kind`
  `voyages…`) de la personne connectée.
- Migration 748 : colonnes de clôture, code de rappel, type de document ; garde de rejeu ajoutée dans `migrate.rs` (648).
- Limite connue : la clôture est refusée si la sortie n'est pas facultative ; le mobile (PR 723) n'affiche pas encore l'état.

## Suites de la contre-revue du 2026-12-22

- **Liste officielle** : les élèves « inscrit » ou « bloqué » dont une autorisation bloquante manque ou est refusée ne figurent plus parmi
  ceux qui partent : section distincte « Autorisation manquante ou bloquée » ; `parti_seul_autorise` et `absent_depart` comptent ;
  refusée tant que la sortie n'est pas autorisée.
- **Rappels** : le passage quotidien des établissements (`passages_quotidiens`, boucle horaire d'`ent-api`) appelle maintenant
  `voyages_rappels_traiter` ; avant, seul le déclenchement manuel de la direction existait.
- **Réouverture** refusée si la date limite est dépassée (elle ne rouvrait que la clôture anticipée, en laissant « closes »).
- **Élève majeur** : l'invitation, la lecture et la signature passent par son **compte élève** (`ent_eleve_compte` ; sa fiche de personne,
  créée au besoin à l'envoi, ne porte aucun compte), plus par ses parents. Sans compte élève, il compte dans « sans compte » (guichet).
- Le contrôle d'état de la signature en ligne ne vise que la **participation** : le droit à l'image et les soins se retirent encore
  pendant le séjour (CV-26).
- **Sortie annulée, refusée, close ou partie** : plus proposée dans « Sorties à signer » et plus signable en ligne (le guichet reste ouvert).
- **Reprise Next.js** : `INSCRIPTIONS_OUVERTES` est repris en « ouverte » (« close » si le retour est passé) ; migration 749.

## Écarts restants avec `main` (non codés)
Voir `COMPARAISON_MAIN_ENT_2026-12-22_DETAIL.md` : règle J-14, élève « en sortie » à l'appel de classe, PDF signé, import des réponses
déjà signées lors de la reprise, nature de demande par établissement (petite PR dédiée), mobile (état de clôture, messages lus).
