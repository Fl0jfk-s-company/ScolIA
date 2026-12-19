# Socle 23, lot B2 — préparation du conseil (livraison, première tranche)

**Fait (2026-12-07)** — migration `2462_conseils_b2_preparation`, types `ent-types::conseils` (suite), service `ent-db::conseils_b2`, droit `conseils.preparer`, 2 événements (`conseils.preparation_ouverte`, `conseils.avis_depose` : identifiants et nature, jamais le texte).

| Spec | Réalisation | Test |
|---|---|---|
| BUL-125 avis par élève (un par auteur, remplaçable) ; BUL-124 note au président ; 600 caractères, élève de la classe à la date d'arrêt | `deposer_avis_a`, `retirer_avis_a`, `lister_avis_a` | `avis_et_notes_au_president` |
| R-B5 une note au président n'est lue que de son auteur et du **président effectif** (délégation comprise) ; le secrétariat n'a pas l'action | filtre SQL de `lister_avis_a`, `conseils.preparer` | `notes_au_president_confidentielles` |
| BUL-125 jusqu'à l'ouverture de la séance | service (conflit) **et** déclencheur `cns_preparation_garde` (insertion, modification, suppression) ; purge permise après `clos` ou `annule` | `preparation_fermee_apres_l_ouverture` |
| BUL-120 ouverture de la préparation (`planifie` → `prepare`, journal des transitions) | `ouvrir_preparation_a` | idem |
| BUL-122 élèves à discuter : motifs d'une liste fermée, plus marqués en tête, aucun auteur ni texte dans la liste ; on ne retire que son marquage | `marquer_eleve_a`, `demarquer_eleve_a`, `lister_a_discuter_a` | `a_discuter_et_etat_de_preparation` |
| BUL-126 état de préparation : nombres seulement (effectif, élèves avec avis ou marqués, notes, professeurs sans avis à relancer) | `etat_preparation_a` | idem |
| D-017 droits : `conseils.preparer` **et** être acteur du conseil (président effectif ou désigné, chef d'établissement, PP, professeur ou CPE convoqué) | `exiger_acteur_du_conseil` | `droits_et_evenements_b2` |

**Droits par défaut** : `conseils.preparer` pour administration, direction, professeurs et CPE (établissement entier ; le service limite aux acteurs du conseil).

**Hors tranche (suites de B2)** : dossier en un clic (moyennes, synthèses, assiduité, « ce qui a changé » : dépendent des socles 21 et 22), propositions en brouillon (`cns_examen`, B3), fiche de dialogue (B8), relance J-3 par le socle 8 (`conseils.rappel_preparation`), synthèse pour les délégués (BUL-128), invitations de cas (déjà en B1), professeurs de groupes (D-022), routes HTTP et écrans. Test de performance A7 (30 élèves, 2 s) : à poser avec le dossier.

**Écarts assumés** : personnes = comptes `ent_user` (§21 disait `personne_id`, cohérent avec B1) ; `cns_marquage` a un `id` (convention des tables) ; la suppression par purge n'est pas encore branchée (aucune règle de conservation posée) ; pas d'événement pour le marquage (donnée de travail, non notifiable).

**Contre-revue (review-sonnet, 2026-12-07)** : aucun défaut élevé. Corrigés : nature et motif figés par le déclencheur, pas d'événement pour une note au président, nombre de notes masqué au secrétariat, `\r\n` normalisé, tests resserrés (SQLSTATE 23514, événements filtrés par conseil, retrait de la note d'un autre, mutation de nature). **Résiduels assumés, à traiter avec les routes** : cloisonnement par élève du professeur (spec §15.2, D-022 : aujourd'hui un acteur du conseil voit les avis de toute la classe ; aucune route n'est exposée) ; journal de consultation des notes (R-V26) ; président effectif évalué à l'instant de la lecture (une délégation du jour du conseil joue dès qu'elle est en cours) ; fonction de purge dédiée ; ouverture de la préparation réservée à la planification (BUL-120 cite aussi le PP).

**Dépendances** : B1 (versé). Aucune sur B0.
