# Droits des parents : parent par parent, rubrique par rubrique

**Niveau : proposé (conception du 2026-12-23), non codé.** Réalise ADM-33 et le §8.6 du socle 4 (`ent_eleve_lien_droit`), et
complète D-342. Demandes de Florian du 2026-12-23 : réglage individuel comme dans Charlemagne ; documents financiers au
payeur ; parents séparés, chacun sa part et ses propres factures.

## 1. Règle

| Situation | Par défaut | Réglable par la direction |
|---|---|---|
| Parent, aucune interdiction | comme aujourd'hui : tout ce que son lien ouvre | fermer une rubrique, ou la rouvrir |
| Parent visé par une interdiction en cours | tout fermé, sauf ses propres factures et ses demandes | rouvrir une rubrique, avec motif |
| Idem, interdiction de communication ou ordonnance de protection | tout fermé, sauf ses propres factures et ses demandes | rien |
| Beau-parent, nouveau conjoint | aucun accès (à confirmer par Florian) | ouvrir une rubrique de lecture |

Inchangé, faute d'avis de Florian : convocation disciplinaire du représentant légal, refus ou retrait d'un accord (D-342).
Une rubrique ouvre une **lecture**. Elle ne donne jamais un acte réservé à l'autorité parentale (signer, orienter, réinscrire).
Fermer la messagerie ou les annonces n'écarte pas une alerte de sécurité (à vérifier au codage, canal par canal).

## 2. Rubriques

| Code | Contenu | Aujourd'hui |
|---|---|---|
| `notes` | notes, bulletins, compétences | colonne `peut_voir_notes` |
| `vie_scolaire` | absences, retards, sanctions | colonne `peut_voir_vs` |
| `justifier_absence` | justifier | colonne |
| `autoriser_sorties` | autoriser une sortie | colonne |
| `emploi_du_temps` | emploi du temps, agenda, changements | pas de réglage |
| `cahier` | cahier de textes, devoirs | pas de réglage |
| `messagerie` | échanges avec l'équipe | pas de réglage |
| `annonces` | annonces et publications | pas de réglage |
| `rendez_vous` | rendez-vous, rencontres | pas de réglage |
| `documents` | coffre, hors argent et convocation disciplinaire | pas de réglage |
| `activites` | périscolaire, sorties, voyages, internat | pas de réglage |

L'argent n'est pas une rubrique : il suit le payeur (§4).

## 3. Où est la règle

- Table `ent_eleve_lien_droit` (lien, code, ouvert, motif, auteur, date) : **seulement les écarts**. Les quatre colonnes
  existantes restent la source de leur rubrique hors interdiction : pas de double vérité.
- Fonction `ent_liens_rubrique(code)` : rend les liens ouverts pour cette rubrique, interdictions comprises. Les lectures et
  les avis d'une rubrique passent par elle au lieu de `ent_eleve_lien_famille`.
- Une réouverture sous interdiction ne vaut que si elle est **postérieure** à toutes les interdictions en cours : une
  nouvelle interdiction referme tout. Cela remplace la version « notes seules » de la migration 6455, jamais poussée.
- Droits : `liens.juridique.gerer` pour fermer ou ouvrir ; `remise.interdire` en plus sous interdiction. Motif obligatoire,
  trace au journal, invisible des familles.
- Écran : sur la fiche de l'élève, un bloc par parent, une ligne par rubrique, « tout ouvrir » et « tout fermer », et l'aperçu
  « ce que voit ce parent ». Côté parent, une rubrique fermée disparaît, avec un texte neutre s'il y arrive par un lien.
- Mobile : le serveur rend la liste des rubriques ouvertes par enfant ; Android et iOS masquent les autres. Le serveur refuse
  dans tous les cas.

## 4. L'argent suit la personne qui paie

**Lu dans le code le 2026-12-23, rien n'a été exécuté pour ce relevé.**

Existe déjà :

- répartition en pourcentage par catégorie et par date (`facturation_payeurs.rs`), une facture par compte de foyer ;
- lecture réservée au payeur du foyer : factures et PDF, échéances, quittances, mandats, avis, relances, part d'un voyage ;
- les applis Android et iOS lisent la même route que le web (`GET /finances/famille`).

À faire :

1. **Ex-conjoints restés dans le même foyer.** `payeurs_liens` additionne leurs parts : une facture, un compte, tout est
   visible des deux. Règle proposée : un foyer commun veut dire un couple qui paie ensemble. Séparés, chacun a son foyer.
   Alerte sur la fiche, et geste guidé pour créer le second foyer. Le sort des pièces déjà émises sur le compte commun est à
   régler avec le fil de la comptabilité.
2. **Coffre.** Un document financier s'ouvre à tout titulaire de l'autorité parentale. Il doit s'ouvrir au payeur à qui il est
   adressé. S'il n'a pas de destinataire et que l'élève a plusieurs foyers payeurs, il reste au personnel jusqu'à ce qu'on
   choisisse son destinataire.
3. **Bourses et aides.** Montants ouverts au payeur et à tout titulaire de l'autorité parentale. Proposé : suivi du dossier
   aux titulaires, montants au payeur, réglage par établissement.
4. **Couple recomposé.** La conjointe non payeuse ne voit rien, même dans le foyer du payeur : déjà vrai pour les factures, à
   protéger par un test. Si elle est payeuse pour **son** enfant dans ce même foyer, elle voit aussi le compte commun : à
   traiter avec le point 1.

## 5. Preuves attendues

Un test par rubrique : deux parents du même enfant, l'un fermé, l'autre non ; lecture, liste, détail, fichier et avis. Puis :
réouverture sous interdiction, nouvelle interdiction qui referme, ordonnance de protection qui bloque, conjoint sans accès.
Argent : 70 / 30 en deux foyers, chacun ne reçoit que sa facture, son PDF, son échéance et sa relance ; le non-payeur, rien.

## 6. Reste à décider

- Florian : le beau-parent fermé par défaut, même dans le foyer du payeur ; les montants des bourses au seul payeur.
- Fil de la comptabilité : qui prend le point 1 du §4, et le sort des pièces déjà émises.
- Juriste : préalable de D-342, inchangé.
