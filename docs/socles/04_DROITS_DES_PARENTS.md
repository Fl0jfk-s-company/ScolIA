# Droits des parents : parent par parent, rubrique par rubrique

**Niveau : implémenté le 2026-12-23 (serveur, web, Android, iOS) ; preuves au §5.** Réalise ADM-33 et le §8.6 du socle 4 (`ent_eleve_lien_droit`), et
complète D-342. Demandes de Florian du 2026-12-23 : réglage individuel comme dans Charlemagne ; documents financiers au
payeur ; parents séparés, chacun sa part et ses propres factures.

## 1. Règle

| Situation | Par défaut | Réglable par la direction |
|---|---|---|
| Parent, aucune interdiction | comme aujourd'hui : tout ce que son lien ouvre | fermer une rubrique, ou la rouvrir |
| Parent visé par une interdiction en cours | tout fermé, sauf ses propres factures et ses demandes | rouvrir une rubrique, avec motif |
| Idem, interdiction de communication ou ordonnance de protection | tout fermé, sauf ses propres factures et ses demandes | rien |
| Beau-parent, nouveau conjoint lié à l'élève | ce que son lien ouvre ; aucune facture (§4) | fermer ou rouvrir une rubrique, partager les factures |

Inchangé, faute d'avis de Florian : convocation disciplinaire du représentant légal, refus ou retrait d'un accord (D-342).
Une rubrique ouvre une **lecture**. Elle ne donne jamais un acte réservé à l'autorité parentale (signer, orienter, réinscrire).
Fermer la messagerie ou les annonces n'écarte pas une alerte de sécurité (à vérifier au codage, canal par canal).

## 2. Rubriques

| Code | Contenu | Aujourd'hui |
|---|---|---|
| `notes` | notes, bulletins, compétences | colonne `peut_voir_notes` |
| `vie_scolaire` | absences, retards, sanctions | colonne `peut_voir_vs` |
| `emploi_du_temps` | emploi du temps, agenda, changements | pas de réglage |
| `cahier` | cahier de textes, devoirs | pas de réglage |
| `messagerie` | échanges avec l'équipe | pas de réglage |
| `annonces` | annonces et publications | pas de réglage |
| `rendez_vous` | rendez-vous, rencontres | pas de réglage |
| `documents` | coffre, hors argent et convocation disciplinaire | pas de réglage |
| `activites` | périscolaire, sorties, voyages, internat | pas de réglage |

« Pas de réglage » décrit l'état d'avant ce lot. Justifier une absence et autoriser une sortie restent des cases du lien : ce sont
des actes. L'argent n'est pas une rubrique : il suit le payeur (§4).

## 3. Où est la règle

- Table `ent_eleve_lien_droit` (lien, code, ouvert, motif, auteur, date) : **seulement les écarts**. Les quatre colonnes
  existantes restent la source de leur rubrique hors interdiction : pas de double vérité.
- Fonction `ent_lien_rubrique_ouverte` et vue `ent_eleve_lien_rubrique` (migration 6455) : une ligne par lien et par rubrique
  ouverte, interdictions comprises. Les lectures et les avis d'une rubrique passent par elle.
- Une réouverture sous interdiction ne vaut que si elle est **postérieure à la prise d'effet** de toutes les interdictions en
  cours (l'heure de pose, ou le début du premier jour si elle court plus tard) : une nouvelle interdiction referme tout. Cela remplace la version « notes seules » de la migration 6455, jamais poussée.
- Droits : `liens.juridique.gerer` pour fermer ou ouvrir ; `remise.interdire` en plus sous interdiction. Motif obligatoire,
  trace au journal, invisible des familles.
- **Lire n'est pas agir** : signer le carnet ou demander la révision d'une note reste refusé sous interdiction, même rubrique
  rouverte.
- **Fils déjà commencés** : ils suivent la rubrique « messagerie », relue à chaque ouverture. Le fil de facturation suit le payeur :
  il reste ouvert sous interdiction de remise, jamais sous interdiction de communication. Dans ce dernier cas, le payeur garde
  ses factures et l'avis neutre de l'ENT (sans montant ni motif).
- Un lien qui porte un réglage, ou des factures restées à son nom, ne s'efface pas : le recréer rouvrirait tout sans trace.
- Écran : sur la fiche de l'élève, un bloc par parent, une ligne par rubrique :
  une case par rubrique, un motif. Côté parent, une rubrique fermée est remplacée par un texte neutre.
- Mobile : le serveur rend la liste des rubriques ouvertes par enfant ; Android et iOS masquent les autres. Le serveur refuse
  dans tous les cas.

## 4. L'argent suit la personne qui paie

Confirmé par Florian le 2026-12-23 : dans un foyer, soit le foyer entier paie, soit une seule personne ; le choix se fait enfant
par enfant ; une case partage les données financières avec l'autre adulte.

| Cas, pour un enfant | Compte débiteur | Qui voit |
|---|---|---|
| Le foyer paie (parents ensemble) | celui du foyer | chaque payeur du foyer |
| Une personne paie seule | un compte à son nom, le même pour tous les enfants qu'elle paie seule | elle seule |
| Partage accordé à un adulte du foyer | celui du payeur | cet adulte lit factures, échéances et quittances ; ni mandat, ni RIB, ni quotient, aucun règlement |

- **Un seul modèle de payeur** : le débiteur reste un `foyer_id`. `ent_eleve_lien_finance` (migration 6456) dit qui paie seul et qui
  partage ; `ent_lien_debiteur` rend le foyer débiteur d'un lien ; `ent_eleve_lien_finances` dit qui voit quel compte. RIB, mandat,
  grille et quotient suivent le `foyer_id` débiteur (partie du fil de la comptabilité).
- **Ex-conjoints restés dans le même foyer** : chacun « paie seul », donc deux comptes et deux factures. Leur foyer de vie ne change
  pas. Les pièces déjà émises restent sur le compte commun : elles ne sont ni déplacées ni réécrites.
- **Compte resté sans payeur** : quand tous passent à « paie seul », ou reviennent ensemble, l'ancien compte reste lu, relancé et
  réglé par ceux qui le payaient, tant qu'il porte des factures ; chacun n'y voit que son propre mandat. Dès que quelqu'un paie de
  nouveau sur ce compte, les autres ne le lisent plus, et les anciens payeurs notés sont oubliés : seuls comptent ceux du moment
  où le compte s'est vidé (`ent_eleve_lien_ancien_compte`, `ent_fin_payeur_compte`).
- **Famille recomposée** : un compte de foyer se lit en entier. Le serveur refuse donc qu'une personne paie pour un enfant et pas
  pour un autre sur le même compte, tant que la direction n'a pas dit qui paie seul ou accordé le partage. Tous les gestes du
  personnel suivent cette règle. Une inscription ou une invitation confirmée n'est pas refusée : le nouveau payeur reçoit son
  propre compte, et la direction peut choisir autrement. Un parent invité qui n'a pas encore répondu compte comme payeur.
  Un foyer déjà mélangé (données importées) ne bloque que le réglage des payeurs, pas les autres gestes sur ses liens.
- Une désignation de payeur datée (socle 24) l'emporte toujours sur les liens.
- Le rang de fratrie se compte compte par compte.
- **Coffre** : un document financier s'adresse à un payeur (`qualite_exigee`), et non au titulaire de l'autorité parentale.
- **Bourses et aides** : échelon et montants au payeur, au partage et à l'élève majeur (`ent_brs_montants_visibles`). L'autre
  titulaire suit le dossier sans les montants, sauf élève sans payeur. **Si plusieurs comptes paient pour l'enfant, aucun parent ne
  les lit** : l'échelon dirait à l'un les ressources de l'autre. Un réglage de l'établissement (`/web/bourses`) les ouvre à tous
  les payeurs et titulaires.
- Le partage vaut **enfant par enfant** (migration 6457). Les factures d'un compte sont préparées à part selon les adultes qui
  les lisent en partage, et un adulte en partage ne lit une facture que si tous les enfants qu'elle porte lui sont partagés. Une
  facture plus ancienne qui réunit plusieurs enfants lui reste fermée. Il ne voit ni crédit, ni mandat, ni règlement.
  Une interdiction en cours pour un seul enfant du compte ferme tout le partage, même posée sur un simple nom. Il ne s'étend pas
  à un compte apparu ensuite : il faut le redire. Le refus d'un compte mêlé entre deux payeurs reste : un payeur lit tout.
  Décochée par défaut.
- Le partage ne couvre pas la part d'un voyage : seul le payeur la voit.

## 5. Preuves attendues

Un test par rubrique : deux parents du même enfant, l'un fermé, l'autre non ; lecture, liste, détail, fichier et avis. Puis :
réouverture sous interdiction, nouvelle interdiction qui referme, ordonnance de protection qui bloque, conjoint sans accès.
Argent : 70 / 30 en deux foyers, chacun ne reçoit que sa facture, son PDF, son échéance et sa relance ; le non-payeur, rien.

## 6. Reste à décider

- Florian : les montants des bourses au seul payeur par défaut, et à aucun parent si deux foyers paient (proposé, codé avec son
  réglage).
- Rang de fratrie quand un parent paie seul : compté par compte (règle actuelle, accord du fil de la comptabilité) ; à rendre
  réglable par établissement. RIB, mandat, grille et quotient par payeur : partie de ce fil, sur le même modèle.
- Juriste : préalable de D-342, inchangé.
